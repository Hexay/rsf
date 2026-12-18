#!/usr/bin/env bash
# The fast gate's queue and daemon: every queued push goes through tools/fastgate.sh alone, oldest first
# (docs/net/replay/FASTGATE.md). usage:
#   tools/fastgate-queue.sh add <branch> | rm <branch> | ls | status | start | stop | once | enable | disable
# add: queue origin/<branch>'s tip; a branch already queued keeps its place at the new sha (a re-push needs no rename).
# tools/ship.sh adds every pushed branch while out/fastgate/enabled exists (main's switch: enable/disable).
# Events, one line each in out/fastgate/events.log: QUEUED START PASS FAIL REQUEUED STOP STOPPED ENABLE DISABLE (NOISE, FULLSET, PROOF-FALLBACK: fastgate.sh).
set -uo pipefail
g=${FG_ROOT:-/srv/agents/work/rustframework}
dir=${FG_DIR:-$g/out/fastgate}
self=$(realpath "$0")
here=$(dirname "$self")
mkdir -p "$dir" || exit 2
q=$dir/queue.txt ev=$dir/events.log
touch "$q" "$ev"
event() { echo "$(date -Is) $*" | tee -a "$ev" >&2; }
# queue.txt: `<branch> <sha>` per line, oldest first; rewritten under the queue lock through a temp file + mv
qlock() { flock "$dir/.queue.lock" "$@"; }
q_set() { awk -v b="$1" -v s="$2" '$1 == b { print b, s; f = 1; next } { print } END { if (!f) print b, s }' "$q" >"$q.tmp" && mv "$q.tmp" "$q"; }
q_rm() { awk -v b="$1" -v s="${2:-}" '!($1 == b && (s == "" || $2 == s))' "$q" >"$q.tmp" && mv "$q.tmp" "$q"; }
export -f q_set q_rm
export q

# one gate: the queue's head; dequeued unless it was re-pushed meanwhile (then its new sha runs next)
pass() {
  local b s line
  [ -s "$dir/enabled" ] || return 1
  read -r b s <"$q" || return 1
  [ -n "${b:-}" ] || return 1
  event "START $b ${s:0:9}"
  line=$(FG_ROOT=$g "$here/fastgate.sh" "$b" "$s" 9>&- | tail -n 1)
  case $line in
    *" FASTGATE PASS "*) event "PASS ${line#* FASTGATE PASS }" ;;
    # the gate's own trouble (fetch, dirty checkout, archive) disables it and keeps the push queued
    *" infra: "*) event "FAIL ${line#* FASTGATE FAIL }"; : >"$dir/enabled"; event "DISABLE gate infra failure"; return 1 ;;
    *"re-queue"*) event "FAIL ${line#* FASTGATE FAIL }"; return 0 ;;
    *) event "FAIL ${line#* FASTGATE FAIL }" ;;
  esac
  qlock bash -c 'q_rm "$0" "$1"' "$b" "$s"
  grep -q "^$b " "$q" && event "REQUEUED $b: pushed again during its gate"
  return 0
}

case ${1:-} in
  add)
    [ $# = 2 ] || { sed -n '4p' "$0" >&2; exit 2; }
    git -C "$g" fetch -q origin "$2" || exit 2
    tip=$(git -C "$g" rev-parse "origin/$2") || exit 2
    qlock bash -c 'q_set "$0" "$1"' "$2" "$tip" && event "QUEUED $2 ${tip:0:9}" ;;
  rm) [ $# = 2 ] || exit 2; qlock bash -c 'q_rm "$0"' "$2" && event "DEQUEUED $2" ;;
  ls) cat "$q" ;;
  enable) echo "$(date -Is) ${2:-by hand}" >"$dir/enabled"; event "ENABLE ${2:-by hand}" ;;
  disable) : >"$dir/enabled"; event "DISABLE ${2:-by hand}" ;;
  stop) date -Is >"$dir/stop"; event "STOP after the running gate" ;;
  status)
    pid=$(cat "$dir/pid" 2>/dev/null)
    if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then echo "running pid $pid"; else echo "not running"; fi
    [ -s "$dir/enabled" ] && echo "enabled: $(cat "$dir/enabled")" || echo "disabled (tools/fastgate-queue.sh enable)"
    echo "queue:"; sed 's/^/  /' "$q"; echo "events:"; tail -n 8 "$ev" | sed 's/^/  /' ;;
  start)
    # Gotcha: bash reads a script lazily, so a copy over bin/ under a running daemon kills it with a syntax error
    flock -n "$dir/.daemon.lock" true || { echo "fastgate-queue: running (pid $(cat "$dir/pid" 2>/dev/null)): stop, wait for STOPPED, then start" >&2; exit 1; }
    mkdir -p "$dir/bin" && cp "$here/fastgate-queue.sh" "$here/fastgate.sh" "$dir/bin/" || exit 2
    : >"$dir/stop"
    setsid nohup "$dir/bin/fastgate-queue.sh" run >>"$dir/daemon.log" 2>&1 </dev/null &
    echo "fastgate-queue: started (tools/fastgate-queue.sh status)" ;;
  run)
    exec 9>"$dir/.daemon.lock"
    flock -n 9 || { echo "fastgate-queue: already running" >&2; exit 1; }
    echo $$ >"$dir/pid"
    event "RUN pid $$"
    while [ ! -s "$dir/stop" ]; do pass || sleep "${FG_POLL:-20}"; done
    event "STOPPED" ;;
  once) pass ;;
  *) sed -n '4p' "$0" >&2; exit 2 ;;
esac
