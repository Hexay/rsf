# Sourced on buildbox by tools/remote-build-host.sh (its probe gets it prepended on stdin). No side effects.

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

# short_of_memory: less available than one job's peak (16 GB): the job would swap and take 10x as long (2026-12-28).
short_of_memory() {
  awk -v need="${RBUILD_NEED_GB:-16}" '$1 == "MemAvailable:" {gb = $2 / 1048576} END {exit !(gb < need)}' "${RBUILD_MEMINFO:-/proc/meminfo}"
}

# stalled: memory nearly gone and every task waited for the disk over half the last minute: code pages are read back
# again and again. Gotcha: the disk figure alone is over 50 % for hours from other users' crawlers, builds run fine.
stalled() {
  RBUILD_NEED_GB=${RBUILD_STALL_GB:-4} short_of_memory && awk '$1 == "full" {split($3, a, "="); v = a[2]} END {exit !(v >= 50)}' "${RBUILD_IOPRESSURE:-/proc/pressure/io}" 2>/dev/null
}

# stall_watch <pgid> <rc file>: cancels the group after RBUILD_STALL_S (120) of `stalled` on end and writes 74 to
# <rc file>, so the client builds elsewhere: a 6-minute compile had run 33 min (2026-12-28). Run it in the background.
stall_watch() {
  local n=0
  while sleep 2; do
    if stalled; then n=$((n + 2)); else n=0; fi
    [ "$n" -lt "${RBUILD_STALL_S:-120}" ] && continue
    echo "machine stalled for $n s: cancelling"
    echo 74 >"$2"
    kill -TERM -- -"$1"
    break
  done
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
