# Sourced on buildbox by tools/remote-build-host.sh and tools/remote-gate-host.sh (their probes get it prepended on
# stdin). No side effects.

# benched: other projects' benchmarks hold ~/bench*.lock (flock) while they run: start nothing then, and SIGSTOP
# a running job until the lock is released.
benched() {
  local f d k
  for f in "$HOME"/bench*.lock; do
    [ -e "$f" ] || continue
    d=$(stat -c %d "$f")
    k=$(printf '%02x:%02x:%s' $((d >> 8)) $((d & 255)) "$(stat -c %i "$f")")
    awk -v k="$k" '$2 != "->" && $6 == k {f = 1} END {exit !f}' /proc/locks && return 0
  done
  return 1
}

# orphan_watch <pgid> <attach file> <log tag>: SIGSTOPs the group while benched; cancels it once no client has held
# a shared flock on <attach file> for RBUILD_ORPHAN_S (120: ServerAlive 45 s + 3 reattaches). Run it in the background.
orphan_watch() {
  local n=0
  while sleep 2; do
    benched && { kill -STOP -- -"$1"; while benched; do sleep 2; done; kill -CONT -- -"$1"; }
    if flock -n -x "$2" true; then n=$((n + 2)); else n=0; fi
    [ "$n" -lt "${RBUILD_ORPHAN_S:-120}" ] && continue
    echo "$3: no client attached for $n s: cancelling (orphan)"
    kill -TERM -- -"$1"
    break
  done
}

# Buildbox share: our use stays under BB_CAP_GB (20, user-approved 2026-12-08); a remote build reserves BB_BUILD_GB,
# a remote gate replay job BB_JOB_MB (research/speed/remote-gate.md § Sharing).
# gate_room <MemAvailable MB> <remote build running 0|1> <its RSS MB>: prints the gate's -j (at most AB_J, default 4)
# or a refusal reason (return 1). MemAvailable less the build's unspent reserve must keep RGATE_MEM_MIN_GB.
gate_room() {
  local cap=$((${BB_CAP_GB:-20} * 1024)) res=$((${BB_BUILD_GB:-16} * 1024)) mem=$1 j
  if [ "$2" = 1 ]; then
    cap=$((cap - res))
    [ "$3" -lt "$res" ] && mem=$((mem - res + $3))
  fi
  j=$((cap / ${BB_JOB_MB:-1700}))
  [ "$j" -gt "${AB_J:-4}" ] && j=${AB_J:-4}
  [ "$j" -ge 1 ] || { echo "no room under ${BB_CAP_GB:-20} GB beside a remote build"; return 1; }
  [ "$mem" -ge $((${RGATE_MEM_MIN_GB:-10} * 1024)) ] || { echo "MemAvailable $(($1 / 1024)) GB ($((mem / 1024)) less the build's reserve)"; return 1; }
  echo "$j"
}

mem_avail_mb() { awk '/^MemAvailable:/ { print int($2 / 1024) }' /proc/meminfo; }

# jobs_rss_mb <jobs dir>: RSS of the live jobs' sessions (each job's <id>.cpid leads one)
jobs_rss_mb() {
  local f p t=0
  for f in "$1"/*.cpid; do
    [ -s "$f" ] && p=$(cat "$f") && kill -0 "$p" 2>/dev/null || continue
    t=$((t + $(ps -o rss= --sid "$p" | awk '{ s += $1 } END { print int(s / 1024) }')))
  done
  echo "$t"
}

# attach_wait <job files prefix> [new]: streams <prefix>.log until the job ends or this ssh's stdin hits EOF (the
# client is gone), holding a shared flock on <prefix>.attach meanwhile; exits with the job's rc, 74 if it has none.
attach_wait() {
  local pid t c
  pid=$(cat "$1.pid") || exit 74
  exec 6>>"$1.attach" 5<&0
  flock -s 6
  tail -n "$([ "${2:-}" = new ] && echo 0 || echo +1)" -f --pid="$pid" "$1.log" 5<&- 6>&- &
  t=$!
  # cat must not hold the session's stdout/stderr open
  cat <&5 >/dev/null 2>&1 6>&- &
  c=$!
  wait -n "$t" "$c"
  kill "$t" "$c" 2>/dev/null
  [ -s "$1.rc" ] || exit 74
  exit "$(cat "$1.rc")"
}
