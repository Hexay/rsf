#!/usr/bin/env bash
# Runs a command under one of the shared locks (rules: docs/net/FIX-AGENT-BRIEF.md § Locks and waiting).
# usage: tools/locked.sh build|gate|vanilla|detab|synth|light <command…>
# Slots, lanes, queue order, gate priority, admission and the log format: docs/net/LOCKS.md.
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
  # the 2nd heavy and vanilla slots are `b`, not `2`: copies of this script without the memory check know only `2`, which
  # is a link to the first slot's lock, so they hold one slot of each at most (LOCKS.md § Memory admission)
  heavy) rels=(out/.heavy.lock); for ((i = 2; i <= ${HEAVY_SLOTS:-2}; i++)); do rels+=("out/.heavy${i/#2/b}.lock"); done ;;
  thin) rels=(out/.thin.lock out/.thin2.lock) ;;
  # .gate-small.lock: the small lane, only for small ab-bytes/det-twice holds (LOCKS.md § Queue order)
  gate) rels=(out/regress/.gate.lock) xrels=(out/regress/.gate-small.lock) ;;
  pending) rels=() ;;
  # detab: one det A/B on the box at a time (tools/ab-bytes.sh, any det entry), taken before its gate hold
  detab) rels=(out/regress/.detab.lock) ;;
  vanilla) rels=(out/.vanilla.lock); for ((i = 2; i <= ${VANILLA_SLOTS:-2}; i++)); do rels+=("out/.vanilla${i/#2/b}.lock"); done ;;
  synth) rels=(out/.synth.lock) ;;
  light) rels=(); for ((i = 1; i <= ${LIGHT_SLOTS:-8}; i++)); do rels+=("out/.light$i.lock"); done ;;
  *) sed -n '3p' "$0" >&2; exit 2 ;;
esac
name=$1; shift
# gate priority: .merge-building / .merge-pending marks cap other build grants (docs/net/LOCKS.md § Gate priority)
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
wave_build=${WAVE_BUILD_SLOTS:-1} wave_pending=${WAVE_PENDING_SLOTS:-0}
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
# remote slots: LOCKS.md § Slots and lanes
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
. "$root/tools/lock-lib.sh" || exit 2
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
    echo "locked.sh: refused: $name requested while this process holds heavy; order is build → heavy (docs/net/LOCKS.md). Take $name outside the heavy hold." >&2
    exit 78 ;;
  detab/*" gate "*)
    echo "locked.sh: refused: detab requested while this process holds gate; order is detab → gate. Take detab first." >&2
    exit 78 ;;
esac
export RSF_HELD_LOCKS="${RSF_HELD_LOCKS:+$RSF_HELD_LOCKS }$name"
case $name in build | heavy | gate) "$root/tools/disk-guard.sh" 15 || exit ;; esac

t0=$(date +%s)
# out/.locks.log: a `got` line when the slot is taken (`got <name> <t0> locker=<this pid> <got> flock=<pid> pid=<cmd pid>
# slot=<lock file> <tree> <cmd>`: an unlogged holder, 2026-11-27's pid 1285734, stays nameable), then one line per finished hold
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
# of a push build's nested calls only heavy (its rustc) is a push too
case $name in build) push=${LOCK_PUSH:-} ;; heavy) push=${LOCK_PUSH_HEAVY:-} ;; *) push= ;; esac
unset LOCK_PUSH LOCK_PUSH_HEAVY
[ -n "$push" ] && prio=1 ctag="[push] " && [ "$name" = build ] && export LOCK_PUSH_HEAVY=1
[ -n "${LOCK_PRIO:-}" ] && prio=0 ctag=${ctag:+[wave] }
[ $prio = 2 ] && [ -n "${LOCK_IDLE:-}" ] && prio=3 ctag="[idle] "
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
  rm -f "$l2q/${ticket##*/}" "$base/out/.mem/wait.$$"
  [ -e "$ticket" ] || return 0
  rm -f "$ticket"
  kill "${reporter:-}" 2>/dev/null
  printf 'left %s %s %s waited=%s %s %s%s\n' "$name" "$t0" "$(date +%s)" "$(($(date +%s) - t0))" "$tree" "$ctag" "$(echo "$*" | cut -c1-120)" >>"$ll" 2>/dev/null
}
trap 'left "$@"' EXIT
trap 'exit 143' TERM
trap 'exit 130' INT
trap 'exit 129' HUP

(
  # killing the subshell alone orphans its sleep, which keeps the caller's cwd (a false holder to out-prune)
  trap 'kill "$s" 2>/dev/null; exit 0' TERM
  while sleep "${LOCK_REPORT_S:-300}" </dev/null >/dev/null 2>&1 & s=$!; wait "$s"; do
    # age_heavy may have renamed it
    ticket=$(echo "$queue"/*."$$")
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
# a light job runs ~5 s in all: a 1 s poll would be a fifth of it
nap=1
[ "$name" = light ] && nap=0.2
while [ -z "$got" ]; do
  same_tree && { kill "$reporter" 2>/dev/null; rm -f "$ticket"; exec "$@"; }
  yielding= merge= up= slots=() lane=local cap=${#locks[@]}
  if [ "$yield" = building ]; then
    if merging building; then merge=1 cap=$wave_build; elif merging pending; then cap=$wave_pending; fi
    [ "$cap" -gt 0 ] || yielding=1
  elif [ -n "$yield" ] && merging "$yield"; then
    yielding=1 merge=1
  fi
  gate_first && yielding=1
  age_heavy
  if [ ${#rlocks[@]} -gt 0 ]; then
    lane=both
    remote_up && up=1 && [ "$prefer" = remote-only ] && lane=remote
  fi
  [ "$(cat "$ticket" 2>/dev/null)" = "$lane" ] || printf '%s' "$lane" >"$ticket"
  if [ "$lane" != remote ] && [ -z "$yielding" ] && [ "$(lane_head local)" = "$ticket" ]; then
    slots=("${locks[@]:0:$cap}")
    [ "$name" = build ] && [ "$cap" = ${#locks[@]} ] && mapfile -t -O ${#slots[@]} slots < <(virtual_slots)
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
  [ ${#slots[@]} -gt 0 ] || { sleep "$nap"; continue; }
  for l in "${slots[@]}"; do
    cmd=("$@") y=$yield rt=
    # a slot inside the building cap is kept when a wave starts building meanwhile
    [ "$yield" = building ] && in_first "$wave_build" "$l" && y=
    is_remote "$l" && { remote_cmd "$@"; cmd=(env RBUILD_SLOT=1 "${cmd[@]}") y= rt='[remote] '; }
    # the command drops our ticket once it holds the slot, so the next waiter can try the other one
    [ "$l" = "$lane2" ] && lane2_cmd 3 "${cmd[@]}" && cmd=(env LOCK_GATE_JMAX=3 "${l2[@]}") rt='[lane2] '
    [ "$l" = "$lane2" ] && [ "${cls%% *}" = small ] && y=
    mem=
    case $name in heavy | vanilla | gate | synth | light) is_remote "$l" || [ ! -f "$root/tools/mem-admit.py" ] || mem=$root/tools/mem-admit.py ;; esac
    # a slot won without the memory for its job is handed back (75) and asked for again; 79: it can't ever have it
    flock -n -E 76 -o "$l" sh -c '[ -n "$1" ] && "$2" pending "$1" && exit 75
      if [ -n "$7" ]; then
        (m=$7 o=$8 t=${3##*/} k=${5%% *} p=${5##*=} w=${6%% *}; shift 8
          exec python3 -I "$m" admit --out "$o" --class "$k" --rank "$t" --locker "$p" --tree "$w" -- "$@")
        case $? in 0) ;; 75) exit 75 ;; *) exit 79 ;; esac
      fi
      g=$(date +%s); echo "$g" >"$0"
      s=${0##*/}; s=${s%%.lock*}; printf "got %s %s flock=%s pid=%s slot=%s %s\n" "$5" "$g" "$PPID" "$$" "${s#.}" "$6" >>"$4" 2>/dev/null; rm -f "$3" "${3%/*}.lane2/${3##*/}"; shift 8; exec "$@"' \
      "$l.$$.got" "$y" "$0" "$ticket" "$ll" "$name $t0 locker=$$" "$tree $rt$ctag$(echo "$*" | cut -c1-120)" "$mem" "$base/out" "${cmd[@]}"
    rc=$?
    [ -e "$l.$$.got" ] && { got=$l; break; }
    [ $rc = 79 ] && { echo "locked.sh: $name refused by tools/mem-admit.py, not run: $(echo "$*" | cut -c1-120)" >&2; exit 79; }
  done
  if [ $rc = 74 ] && is_remote "$got"; then
    echo "down rc74 $(date -Is)" >"$rstate"
    echo "locked.sh: buildbox unusable, queueing for a local slot" >&2
    rm -f "$got.$$.got"
    got=
    : >"$ticket"
    continue
  fi
  [ -z "$got" ] && sleep "$nap"
done
kill "$reporter" 2>/dev/null
printf '%s %s %s %s rc=%s %s %s\n' "$name" "$t0" "$(cat "$got.$$.got" 2>/dev/null || echo -)" "$(date +%s)" "$rc" \
  "$tree" "$(case $got in */.rbuild* | */.gate-remote.lock) printf '[remote] ' ;; */.gate-small.lock) printf '[lane2] ' ;; esac; printf '%s' "$ctag"; echo "$*" | cut -c1-120)" >>"$ll" 2>/dev/null
rm -f "$got.$$.got"
exit $rc
