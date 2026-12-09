#!/usr/bin/env bash
# buildbox half of tools/remote-gate.sh (see there), run from ~/rsf-gate/tree/tools.
# usage: remote-gate-host.sh probe | start <id> <replay-A> <replay-B> <entry>… | wait <id> [new] | cancel <id>
# ~/rsf-gate: tree/ (the requester's data/ and these tools, out/ bakes, pins and ab-cache; a git repo only because
# ab-bytes.sh asks git for its top), bin/<sha>/replay, native/ (vanilla's libRustNative.so, never anywhere else),
# ab/<id>/ (the A/B's --out), jobs/<id>.* (as tools/remote-build-host.sh's, orphans and bench locks alike).
# One job at a time. Alone it also holds the build slot (~/rsf-build/slot1.lock) and runs at AB_J; beside a remote
# build, at the -j left under the 20 GB cap (remote-host-lib.sh gate_room). Exit 74 = unusable; probe prints the reason.
set -uo pipefail
self=$(realpath "$0")
G=$HOME/rsf-gate
J=$G/jobs
declare -F benched >/dev/null || . "${self%/*}/remote-host-lib.sh"
slot=$HOME/rsf-build/slot1.lock
busy() { [ -e "$1" ] && ! flock -n "$1" true; }
# room <remote build running 0|1>: gate_room on this host's numbers
room() { gate_room "$(mem_avail_mb)" "$1" "$([ "$1" = 1 ] && jobs_rss_mb "$HOME/rsf-build/jobs" || echo 0)"; }
mode=${1:-}
shift
case $mode in
probe)
  benched && { echo "bench lock held"; exit 74; }
  busy "$G/gate.lock" && { echo "remote gate busy"; exit 74; }
  beside=0
  busy "$slot" && beside=1
  read -r l1 _ </proc/loadavg
  # a remote build's own RBUILD_JOBS don't count against the load cap
  awk -v l="$l1" -v o=$((beside * ${RBUILD_JOBS:-4})) -v m="${RGATE_LOAD_MAX:-10}" 'BEGIN { exit !(l - o < m) }' || { echo "load1 $l1"; exit 74; }
  why=$(room "$beside") || { echo "$why"; exit 74; }
  ;;
start)
  id=$1 a=$2 b=$3
  shift 3
  mkdir -p "$J" "$G/ab" && cd "$G/tree" || exit 74
  [ -d .git ] || git init -q || exit 74
  # the job inherits both locks and holds them for its whole run; the slot only when no remote build has it
  exec 8>"$G/gate.lock" 9>"$slot"
  flock -n 8 || { echo "remote gate busy" >&2; exit 74; }
  # Gotcha: not $b, replay B's path (2026-12-08: B went out as "0", every remote A/B failed)
  beside=0
  flock -n 9 || { beside=1; exec 9>&-; }
  benched && { echo "bench lock held" >&2; exit 74; }
  j=$(room "$beside") || { echo "$j" >&2; exit 74; }
  export AB_J=$j RGATE_BESIDE=$beside
  find "$J" "$G/ab" -mindepth 1 -maxdepth 1 -mtime +1 -exec rm -rf {} +
  find "$G/bin" -mindepth 1 -maxdepth 1 -atime +2 -exec rm -rf {} +
  # a cancelled job's run dirs (ab-bytes.sh deletes its own on the way out)
  find out/regress -mindepth 2 -maxdepth 2 -name 'last-*' -exec rm -rf {} +
  : >"$J/$id.attach"
  setsid nohup "$self" job "$id" "$a" "$b" "$@" >"$J/$id.log" 2>&1 </dev/null &
  echo $! >"$J/$id.pid"
  ;;
job)
  id=$1
  shift
  echo "remote-gate-host: -j $AB_J$([ "$RGATE_BESIDE" = 1 ] && echo ", beside a remote build")"
  # AB_* from the client's start line (remote-gate.sh); the key-relevant RSF_* stay as the requester's keys say
  setsid env AB_HELD=1 AB_OUT="$G/ab/$id" RSF_GATE_HELD=1 RSF_RUSTNATIVE="$G/native/libRustNative.so" \
    nice -n 10 tools/ab-bytes.sh "$@" 8>&- 9>&- &
  cpid=$!
  echo "$cpid" >"$J/$id.cpid"
  orphan_watch "$cpid" "$J/$id.attach" remote-gate-host 8>&- 9>&- &
  watch=$!
  wait "$cpid"
  rc=$?
  kill "$watch" 2>/dev/null
  wait
  echo "$rc" >"$J/$id.rc"
  ;;
wait) attach_wait "$J/$1" "${2:-}" ;;
cancel) kill -TERM -- -"$(cat "$J/$1.cpid")" 2>/dev/null ;;
*) sed -n '3p' "$0" >&2; exit 2 ;;
esac
