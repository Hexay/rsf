#!/usr/bin/env bash
# Wave daemon: starts a merge wave whenever main has queued pins and none runs (docs/net/replay/MERGING.md § Wave daemon).
# usage: tools/wave-daemon.sh add <branch>[@sha] | rm <branch> | ls | start | stop | pause [why] | resume | status
#        | once [--dry]   (one pass in the foreground; --dry: checks and plan, no wave)
# Main alone adds pins, after judging accepts and declared entries; --install is refused (installs are main's solo
# waves). Before each wave: the gate queue's head goes first, then tools/wave-checks.sh (a failed check pauses). A
# wave runs every runnable pin through merge-batch; an unattributed non-regress failure bisects the pins by halves.
# Events (one line each, out/wave-daemon/events.log): START LANDED HELD NEEDS-MAIN MOVED WARN BISECT CONFLICT STALE
# PAUSE RESUME GATE-FIRST. WD_ROOT: the main checkout (default MB_ROOT or /srv/agents/work/rustframework).
set -uo pipefail
g=${WD_ROOT:-${MB_ROOT:-/srv/agents/work/rustframework}}
dir=${WD_DIR:-$g/out/wave-daemon}
mb=${WD_MB:-$g/out/coord/merge-batch.sh}
poll=${WD_POLL:-30}
self=$(realpath "$0")
here=$(dirname "$self")
mkdir -p "$dir/waves" || exit 2
q=$dir/queue.txt next=$dir/next.txt ev=$dir/events.log
touch "$q" "$next" "$ev"

event() { echo "$(date -Is) $*" | tee -a "$ev" >&2; }
# queue.txt: `<branch> <sha>` per line, oldest first; every rewrite under the queue lock, through a temp file + mv
qlock() { flock "$dir/.queue.lock" "$@"; }
q_set() { # q_set <branch> <sha>: replace in place, else append
  awk -v b="$1" -v s="$2" '$1 == b { print b, s; f = 1; next } { print } END { if (!f) print b, s }' "$q" >"$q.tmp" && mv "$q.tmp" "$q"
}
q_rm() { awk -v b="$1" '$1 != b' "$q" >"$q.tmp" && mv "$q.tmp" "$q"; }
q_has() { awk -v b="$1" -v s="$2" '$1 == b && $2 == s { f = 1 } END { exit !f }' "$q"; }
export -f q_set q_rm
export q

paused() { [ -s "$dir/paused" ]; }
pause() { echo "$*" >"$dir/paused"; event "PAUSE $*"; }

# agent gate requests waiting (tools/locked.sh tickets <class>.<ns>.<pid>; class 0 = a wave)
gate_waiters() {
  local f
  for f in "${WD_LOCKQ:-$g/out/.locks.queue/gate}"/[12].*; do
    [ -e "$f" ] && kill -0 "${f##*.}" 2>/dev/null && return 0
  done
  return 1
}
# the gate queue's head goes before a wave: wait for a `got gate` logged after now, or no waiter (cap WD_GATE_WAIT_S)
gate_first() {
  local log=${WD_LOCKLOG:-$g/out/.locks.log} n t0
  gate_waiters || return 0
  n=$(wc -l <"$log" 2>/dev/null || echo 0) t0=$(date +%s)
  event "GATE-FIRST an agent's gate request is waiting; the wave starts after it gets the gate"
  while gate_waiters && ! tail -n +"$((n + 1))" "$log" 2>/dev/null | grep '^got gate ' >/dev/null; do
    [ $(($(date +%s) - t0)) -lt "${WD_GATE_WAIT_S:-3600}" ] || { event "GATE-FIRST waited ${WD_GATE_WAIT_S:-3600} s; starting"; return 0; }
    sleep "$poll"
  done
}

# plan: the queued pins (or the bisect half in next.txt) that pass tools/wave-checks.sh; 1 = paused
plan() {
  local only line
  only=$(cat "$next")
  mapfile -t pins < <(awk -v only=" $(echo $only) " 'only == "  " || index(only, " " $1 " ") { print $1 "=" $2 }' "$q")
  [ ${#pins[@]} -gt 0 ] || { [ -n "$only" ] && : >"$next"; return 1; }
  run=()
  while read -r line; do
    case $line in
      run\ *) run+=("${line#run }") ;;
      PAUSE\ *) pause "${line#PAUSE }"; return 1 ;;
      STALE\ *|CONFLICT\ *) grep -qxF "$line" "$dir/seen" 2>/dev/null || { event "$line"; echo "$line" >>"$dir/seen"; } ;;
    esac
  done < <("$here/wave-checks.sh" "$g" "$mb" "${pins[@]}" 9>&-)
  [ ${#run[@]} -gt 0 ]
}

# judge one wave's merge-batch log: dequeue landed and held pins, bisect an unattributed failure
judge() {
  local log=$1 p sha line why st un=()
  for p in "${run[@]}"; do
    sha=$(awk -v b="$p" '$1 == b { print $2 }' "$q")
    if grep -qxF "VERIFIED $p" "$log" || grep -q "^LANDED $p " "$log"; then
      event "LANDED $p ${sha:0:9}"; qlock bash -c 'q_rm "$0"' "$p"
    elif line=$(grep -m1 "^NOT LANDED $p: " "$log"); then
      why=${line#NOT LANDED $p: } st=${why%%:*}
      case $why in
        *"on origin/master"*) pause "merge-batch: $why"; return ;;
        held:*) ;;
        *"no single branch named"*)
          case $st in
            regress) event "NEEDS-MAIN $p: $why"; qlock bash -c 'q_rm "$0"' "$p" ;;
            hashes*) pause "wave infra: $why"; return ;;
            *) un+=("$p") ;;
          esac ;;
        regress:*|bytes:*) event "NEEDS-MAIN $p: $why"; qlock bash -c 'q_rm "$0"' "$p" ;;
        *) event "HELD $p: $why"; qlock bash -c 'q_rm "$0"' "$p" ;;
      esac
    elif grep -qxF "NOT LANDED $p" "$log" && grep -q '^PREFLIGHT ' "$log"; then
      # merge-batch's preflight lists every pin as NOT LANDED; only the named ones failed it
      line=$(grep -m1 "^PREFLIGHT .* FAIL $p\$" "$log") && { event "HELD $p: ${line% "$p"}"; qlock bash -c 'q_rm "$0"' "$p"; }
    else
      pause "no result line for $p in $log"; return
    fi
  done
  grep -E '^WAVE (MOVED|WARN) ' "$log" | awk '!seen[$0]++' | while read -r _ kind rest; do event "$kind $rest"; done
  if [ ${#un[@]} -ge 2 ]; then
    printf '%s\n' "${un[@]:0:$(((${#un[@]} + 1) / 2))}" >"$next"
    event "BISECT ${un[*]:0:$(((${#un[@]} + 1) / 2))} | ${un[*]:$(((${#un[@]} + 1) / 2))}"
  elif [ ${#un[@]} = 1 ]; then
    event "HELD ${un[0]}: $(grep -m1 "^NOT LANDED ${un[0]}: " "$log" | sed "s/^NOT LANDED ${un[0]}: //")"; qlock bash -c 'q_rm "$0"' "${un[0]}"
  fi
}

# one pass: 0 = a wave ran or nothing to do, 1 = paused or blocked
pass() {
  local dry=${1:-} stamp log rc
  [ -s "$dir/stop" ] && return 1
  paused && return 1
  [ -s "$q" ] || return 0
  flock -n "$g/out/coord/.wave.lock" true || { [ -z "$dry" ] || echo "a wave holds out/coord/.wave.lock: none starts"; return 0; }
  [ -n "$dry" ] || gate_first
  plan || return 1
  if [ -n "$dry" ]; then echo "would run: ${run[*]}"; return 0; fi
  : >"$next"
  stamp=$(date +%Y%m%d-%H%M%S) log=$dir/waves/$stamp.log
  event "START $stamp ${run[*]}"
  # Gotcha: fd 9 is the daemon lock; a wave's detached child that kept it blocked the next start (2026-12-10)
  "$mb" --no-wait "${run[@]}" >"$log" 2>&1 9>&-
  rc=$?
  [ $rc = 75 ] && { event "WARN $stamp: another wave held the lock; not started"; return 0; }
  judge "$log"
}

case ${1:-} in
  add)
    [ $# = 2 ] || { echo "wave-daemon: add <branch>[@sha] (installs are main's solo waves: no --install)" >&2; exit 2; }
    b=${2%@*} want=${2#*@}; [ "$want" = "$2" ] && want=
    git -C "$g" fetch -q origin "$b" || exit 2
    tip=$(git -C "$g" rev-parse "origin/$b") || exit 2
    [ -z "$want" ] || [[ $tip == "$want"* ]] || { echo "wave-daemon: origin/$b is ${tip:0:9}, not $want" >&2; exit 2; }
    qlock bash -c 'q_set "$0" "$1"' "$b" "$tip" && event "QUEUED $b ${tip:0:9}" ;;
  rm) [ $# = 2 ] || exit 2; qlock bash -c 'q_rm "$0"' "$2" && event "DEQUEUED $2" ;;
  ls) cat "$q" ;;
  pause) pause "${2:-by hand}" ;;
  resume) : >"$dir/paused"; : >"$dir/stop"; event "RESUME" ;;
  stop) echo "$(date -Is)" >"$dir/stop"; event "STOP after the running wave" ;;
  status)
    pid=$(cat "$dir/pid" 2>/dev/null)
    if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then echo "running pid $pid"; else echo "not running"; fi
    paused && echo "paused: $(cat "$dir/paused")"
    [ -s "$dir/stop" ] && echo "stopping after the running wave"
    echo "queue:"; sed 's/^/  /' "$q"; echo "events:"; tail -n 8 "$ev" | sed 's/^/  /' ;;
  start)
    # Gotcha: bash reads a script lazily, so copying over bin/ under a running daemon kills it with a syntax error
    flock -n "$dir/.daemon.lock" true || { echo "wave-daemon: running (pid $(cat "$dir/pid" 2>/dev/null)), or a child holds its lock: stop, wait for STOPPED, then start" >&2; exit 1; }
    # run from a copy: merge-batch resets the main checkout this script may live in
    mkdir -p "$dir/bin" && cp "$here/wave-daemon.sh" "$here/wave-checks.sh" "$dir/bin/" || exit 2
    : >"$dir/stop"
    setsid nohup "$dir/bin/wave-daemon.sh" run >>"$dir/daemon.log" 2>&1 </dev/null &
    echo "wave-daemon: started (status: tools/wave-daemon.sh status)" ;;
  run)
    exec 9>"$dir/.daemon.lock"
    flock -n 9 || { echo "wave-daemon: already running" >&2; exit 1; }
    echo $$ >"$dir/pid"
    event "RUN pid $$"
    while [ ! -s "$dir/stop" ]; do pass || true; sleep "$poll"; done
    event "STOPPED" ;;
  once) pass "${2:-}" ;;
  *) sed -n '3,4p' "$0" >&2; exit 2 ;;
esac
