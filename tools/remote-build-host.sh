#!/usr/bin/env bash
# buildbox half of tools/remote-build.sh, run from the synced checkout <dir> (see there).
# usage: remote-build-host.sh probe | start <id> <dir> <commit> <dirty> <slots> <cargo args…> | wait <id> [new]
#        | cancel <id>
# Jobs run detached (setsid nohup) so a dropped ssh never kills a build; files in ~/rsf-build/jobs/<id>.*.
# Orphans: `wait` holds a shared flock on <id>.attach until its stdin hits EOF (remote-build.sh keeps it open
# while it lives), and a job with no client attached for RBUILD_ORPHAN_S cancels itself, so a SIGKILLed client,
# a "job lost" fallback or an unreachable box leaves no build running (2026-11-27: two orphaned replay builds
# overlapped another build and buildbox stopped answering ssh). Bench locks: tools/remote-host-lib.sh.
# Exit 74 = unusable (bench lock held, too little free memory, toolchain missing, all slots busy, job lost).
set -uo pipefail
self=$(realpath "$0")
R=$HOME/rsf-build
J=$R/jobs
# a probe arrives on stdin with the lib prepended
declare -F benched >/dev/null || . "${self%/*}/remote-host-lib.sh"
export PATH=$HOME/.cargo/bin:$PATH RUSTUP_TOOLCHAIN=1.99.0 CARGO_HOME=$R/.cargo SCCACHE_DIR=$R/sccache \
  SCCACHE_SERVER_PORT=4227 SCCACHE_CACHE_SIZE=25G RSF_RUSTC_SLOT=remote \
  RSF_REMOTE_HEAVY=$R/heavy.lock RSF_REMOTE_HEAVY_LOG=$J/heavy.log
job_runs() { flock -n -E 75 "$R/slot1.lock" true 2>/dev/null; [ $? = 75 ]; }
mode=${1:-}
shift
case $mode in
probe)
  benched && { echo "bench lock held" >&2; exit 74; }
  # our own running job is what holds the memory: "up", callers wait for its slot instead of building at home
  short_of_memory && ! job_runs && { echo "too little free memory" >&2; exit 74; }
  rustc -V >/dev/null 2>&1 || { echo "toolchain 1.99.0 missing" >&2; exit 74; }
  ;;
start)
  id=$1 dir=$(realpath -m "$2") commit=$3 dirty=$4 slots=$5
  shift 5
  # the host's cap, 1 job: a job peaks near 16 GB (rsf_server rustc 13.7-16.0 GB RSS), two don't fit in
  # user-1000.slice's MemoryHigh=26G (2026-11-27 livelock) nor the 20 GB agreed for buildbox; a client's
  # REMOTE_SLOTS can't raise it
  slots=1
  benched && { echo "bench lock held" >&2; exit 74; }
  short_of_memory && { echo "too little free memory" >&2; exit 74; }
  mkdir -p "$J"
  cd "$dir" || exit 74
  touch .
  # drop files the checkout no longer has (a stale mod.rs beside a new foo.rs breaks the build)
  find . \( -path ./target -o -path ./out \) -prune -o \( -type f -o -type l \) -print | sed 's#^\./##' | sort >"$J/$id.have"
  sort -z "$dir.files" | tr '\0' '\n' | comm -23 "$J/$id.have" - | tr '\n' '\0' | xargs -0 -r rm -f
  ln -sfn "$R/data" out
  # checkouts: 5 GB (replay) to 18 GB (+ rsf-server tests) of target each. Drop the least recently
  # used beyond RBUILD_CAP_GB, and any idle 4 days. Gotcha: a checkout is "used" when its mtime is
  # fresh (remote-build.sh touches it before syncing) and while a job holds its lock; evicting by
  # mtime alone deleted checkouts mid-build (2026-11-20: "could not execute tools/rustc-wrap.sh").
  evict() {
    exec 7>"$1.lock"
    flock -n -x 7 || { exec 7>&-; return 1; }
    rm -rf "$1" "$1.files"
    exec 7>&-
  }
  checkouts() { find "${dir%/*}" -mindepth 1 -maxdepth 1 -type d ! -name rust-builds ! -path "$dir" "$@"; }
  for old in $(checkouts -mtime +4); do evict "$old"; done
  for old in $(checkouts -mmin +30 -printf '%T@ %p\n' | sort -n | cut -d' ' -f2); do
    [ "$(checkouts -print0 | du -cs --block-size=1G --files0-from=- | tail -n 1 | cut -f1)" -gt "${RBUILD_CAP_GB:-120}" ] || break
    evict "$old"
  done
  export RSF_INSTALL=${dir%/*}/rust-builds/26139947
  export RSF_RUSTNATIVE=$RSF_INSTALL/RustDedicated_Data/Plugins/libRustNative.so
  find "$J" -type f -mtime +1 -delete
  SCCACHE_IDLE_TIMEOUT=900 sccache --start-server >/dev/null 2>&1
  # both locks are taken after the sccache server starts, so neither fd leaks into it; the job
  # inherits them. The checkout lock (shared) is held for the job's whole run: eviction skips it.
  exec 8>"$dir.lock"
  flock -s 8
  for ((i = 1; i <= slots; i++)); do
    exec 9>"$R/slot$i.lock"
    flock -n 9 && break
  done
  [ "$i" -le "$slots" ] || { echo "all $slots buildbox slots busy" >&2; exit 74; }
  : >"$J/$id.attach"
  # the job inherits fds 8 (checkout lock) and 9 (slot)
  RSF_BUILD_COMMIT=$commit RSF_BUILD_DIRTY=$dirty setsid nohup "$self" job "$id" "$@" >"$J/$id.log" 2>&1 </dev/null &
  echo $! >"$J/$id.pid"
  ;;
job)
  id=$1
  shift
  setsid nice -n 10 cargo "$@" > >(awk -v j="$J/$id.json" '/^\{"reason":/ {print > j; next} {print; fflush()}') 9>&- &
  cpid=$!
  echo "$cpid" >"$J/$id.cpid"
  orphan_watch "$cpid" "$J/$id.attach" remote-build-host 9>&- &
  watch=$!
  stall_watch "$cpid" "$J/$id.stalled" 9>&- &
  watch="$watch $!"
  wait "$cpid"
  rc=$?
  [ -s "$J/$id.stalled" ] && rc=74
  # shellcheck disable=SC2086
  kill $watch 2>/dev/null
  wait
  # the target dir: target/, or <dir>/target/ for a separate workspace (crates/rsf-physx, tools/mono-oracle via --manifest-path)
  t=$(grep -o "\"executable\":\"$PWD/[^\"]*\"" "$J/$id.json" 2>/dev/null | head -n 1 |
    sed -n "s#\"executable\":\"$PWD/\(\([^/\"]*/\)*target\)/.*#\1#p")
  t=${t:-target}
  grep -o '"executable":"[^"]*"' "$J/$id.json" 2>/dev/null | sed "s#\"executable\":\"$PWD/$t/##; s#\"\$##" >"$J/$id.exe"
  # "<exe> <package dir>" (relative): remote-build.sh runs `cargo test` executables locally from there
  sed -n "s#.*\"manifest_path\":\"$PWD/\?\([^\"]*\)Cargo.toml\".*\"executable\":\"$PWD/$t/\([^\"]*\)\".*#\2 ./\1#p" \
    "$J/$id.json" >"$J/$id.man" 2>/dev/null
  # libsteam_api.so stays in steamworks-sys's OUT_DIR; executables load it from beside themselves
  for p in $(sed 's#/.*##' "$J/$id.exe" | sort -u); do
    ls -t "$t/$p"/build/steamworks-sys-*/out/libsteam_api.so 2>/dev/null | head -n 1 | sed "s#^$t/##"
  done >"$J/$id.steam"
  echo "$rc" >"$J/$id.rc"
  ;;
wait) attach_wait "$J/$1" "${2:-}" ;;
cancel)
  kill -TERM -- -"$(cat "$J/$1.cpid")" 2>/dev/null
  ;;
*) sed -n '3,4p' "$0" >&2; exit 2 ;;
esac
