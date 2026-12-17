#!/usr/bin/env bash
# The B side of tools/ab-bytes.sh --remote on buildbox: builds replay at a commit there (gate profile, cargo -j 6) and
# replays entries fresh (-j 6), so a full proof holds no local build or gate slot. Bytes match this box's but for the
# host-bound entries, which replay here with the binary built there (docs/net/replay/FASTGATE.md § Remote), so master's
# side stays the local baseline.
# usage: tools/remote-regress.sh run <host> <commit> <ab-run dir> <entry>…   (in a checkout)
#          → <dir>/b.regress.txt, b/<entry>.sums, b.build-info.json, remote.txt (times, load); exit 0, 1 job failed, 74 host unusable
#        tools/remote-regress.sh fetch <host> <ab-run dir> <entry>      that entry's run dir → <dir>/b/<entry>
#        tools/remote-regress.sh cancel <host> <ab-run dir>
# Host side: everything under ~/rsf-prove (mode 700): bare repo + one checkout (src), out/ (truth, physics, … and the
# entries' stores, rsync'd incrementally), install/ (libRustNative, cfg/ai). Never out/decomp. One job at a time: it
# holds ~/rsf-build/slot1.lock, the box's remote-build slot (tools/remote-build-host.sh), so remote builds go local
# meanwhile; while another project's bench lock is held (tools/remote-host-lib.sh) the job is SIGSTOPped.
# Env: RREGRESS_J (6) replays, RREGRESS_CARGO_J (6), RREGRESS_DATA (out/ paths synced), RREGRESS_MIN_GB (60) free disk.
set -uo pipefail
P=rsf-prove
cmd=${1:-}; shift || true
case $cmd in
host-*) ;;
*)
  host=${1:?usage: see header}; shift
  cm=${XDG_RUNTIME_DIR:-/tmp}/rregress-%C
  r() { (cd / && exec ssh -o ConnectTimeout=20 -o BatchMode=yes -o ServerAliveInterval=15 -o ControlMaster=auto -o ControlPath="$cm" -o ControlPersist=120 "$host" "$@"); }
  rs() { rsync --timeout=300 -z --compress-choice=zstd --compress-level=1 -e "ssh -o ConnectTimeout=20 -o BatchMode=yes -o ControlPath=$cm" "$@"; }
  ;;
esac

case $cmd in
run)
  sha=$(git rev-parse --verify "${1:?}^{commit}") || exit 2
  out=$(realpath -m "${2:?}") id=$(basename "$2"); shift 2
  [ $# -gt 0 ] || { sed -n '5p' "$0" >&2; exit 2; }
  top=$(git rev-parse --show-toplevel) || exit 2
  mkdir -p "$out/b" || exit 2
  # host-bound: their bytes follow the CPU vendor, not the binary (PhysX; buildbox is Intel, this box AMD): the binary
  # built there replays them here
  here=() there=()
  for e; do case " ${RREGRESS_LOCAL-det-combat-catapult det-vehicle-crash} " in *" $e "*) here+=("$e") ;; *) there+=("$e") ;; esac; done
  set -- "${there[@]}"
  log() { echo "$(date +%T) $*" >>"$out/remote.txt"; }
  t0=$(date +%s)
  r "umask 077; mkdir -p $P/out $P/install $P/jobs && chmod 700 $P && cd $P && { [ -d repo.git ] || git init -q --bare repo.git; } &&
     [ \$(df --output=avail -BG . | tail -n 1 | tr -dc 0-9) -ge ${RREGRESS_MIN_GB:-60} ] || { echo 'under ${RREGRESS_MIN_GB:-60} GB free' >&2; exit 74; }" ||
    { log "host unusable"; exit 74; }
  git -C "$top" push -q "ssh://$host/~/$P/repo.git" "+$sha:refs/rr/$id" 2>>"$out/remote.txt" || { log "push failed"; exit 74; }
  data=${RREGRESS_DATA:-truth/26139947 truth/farming-plants physics/26139947 building/26139947 combat/26139947 climate/26139947 occlusion/26139947 plugins/26139947 ledger nav physx/src}
  # out/ files the build include!s (as tools/remote-build.sh)
  data+=" $(git -C "$top" grep -ohE 'include(_str|_bytes)?!\(concat!\(env!\("CARGO_MANIFEST_DIR"\), "(/\.\.)+/out/[^"]+"' -- '*.rs' |
    sed -E 's#.*/out/([^"]+)"$#\1#' | sort -u | paste -sd' ')"
  : >"$out/remote.entries"
  [ $# = 0 ] || printf '%s\n' "$@" >"$out/remote.entries"
  # the entries' stores: top-level files only, never run dirs (last-*), the outcome cache or coverage
  (cd "$top/out/regress" && for e in "$@"; do find "$e" -maxdepth 1 -type f ! -name '.*' ! -name 'last-*' ! -name coverage.json; done) >"$out/remote.stores"
  inst=${RSF_INSTALL:-/srv/agents/work/rust-builds/26139947}
  # shellcheck disable=SC2086
  { (cd "$top/out" && rs -aR --delete --stats $data "$host:$P/out/") &&
    (cd "$top/out/regress" && rs -a --files-from="$out/remote.stores" --stats . "$host:$P/out/regress/") &&
    rs -aR "$inst/./cfg/ai" "$inst/./RustDedicated_Data/Plugins/libRustNative.so" "$host:$P/install/" &&
    rs -a "$0" "$host:$P/jobs/$id.sh" && rs -a "$out/remote.entries" "$host:$P/jobs/$id.entries"; } >"$out/remote.sync.txt" 2>&1 ||
    { log "sync failed ($out/remote.sync.txt)"; exit 74; }
  log "synced in $(($(date +%s) - t0))s: $(awk '/^Total bytes sent/ {gsub(",", "", $4); s += $4} END {printf "%.0f MB up", s / 1e6}' "$out/remote.sync.txt")"
  r "bash $P/jobs/$id.sh host-start $id $sha" || { log "start failed"; exit 74; }
  trap 'r "bash $P/jobs/$id.sh host-cancel $id" </dev/null; exit 130' INT TERM HUP
  down=0
  while sleep 30; do
    if s=$(r "bash $P/jobs/$id.sh host-rc $id" </dev/null); then down=0; else down=$((down + 30)); fi
    [ "$down" -ge 1800 ] && { log "host unreachable for 30 min: job left running"; exit 74; }
    [ -n "$s" ] && [ "$s" != running ] && break
  done
  rs -a "$host:$P/jobs/$id/" "$out/remote/" >/dev/null 2>&1 || { log "fetch failed"; exit 1; }
  cp "$out/remote/regress.txt" "$out/b.regress.txt" 2>/dev/null
  cp "$out/remote/sums/"*.sums "$out/b/" 2>/dev/null
  cp "$out/remote/build-info.json" "$out/b.build-info.json" 2>/dev/null
  log "job rc $s: $(paste -sd' ' "$out/remote/times" 2>/dev/null); $(awk '{ l[NR] = $2; a = (NR == 1 || $3 + 0 < a) ? $3 + 0 : a } END { n = asort(l); if (n) printf "load 1-min median %s, max %s, min avail %sG", l[int((n + 1) / 2)], l[n], a }' "$out/remote/load.txt" 2>/dev/null)"
  [ "$s" = 0 ] || { tail -n 5 "$out/remote/build.txt" >>"$out/remote.txt" 2>/dev/null; exit 1; }
  if [ ${#here[@]} -gt 0 ]; then
    t=$(date +%s)
    mkdir -p "$out/bin" && rs -aW "$host:$P/src/target/sim/replay" "$out/bin/replay" && cp --reflink=auto "$out/bin/replay" "$out/bin/replay-physx" ||
      { log "fetching the replay binary failed"; exit 1; }
    (cd "$top" && . tools/rundir-lib.sh &&
      LOCK_ENTRIES=${#here[@]} tools/locked.sh gate "$out/bin/replay" regress run --fresh -j 2 "${here[@]}" >"$out/local.regress.txt" 2>&1
      rerun_timeouts "$out/bin/replay" "$out/local.regress.txt" --fresh
      for e in "${here[@]}"; do
        d=$(last_run_dir "$e" "$out/local.regress.txt")
        [ -n "$d" ] && [ -d "$d" ] && cp -r --reflink=auto "$d" "$out/b/$e" && run_sums "$d" | sort >"$out/b/$e.sums"
      done)
    cat "$out/local.regress.txt" >>"$out/b.regress.txt"
    tools/rm-out.sh "$out/bin" >/dev/null
    log "host-bound here: ${here[*]} in $(($(date +%s) - t))s"
  fi
  ;;
fetch)
  out=$(realpath -m "${1:?}") e=${2:?}
  [ -e "$out/b/$e" ] && exit 0
  d=$(awk -v e="$e" '$1 == e { print $2 }' "$out/remote/rundirs.txt" 2>/dev/null)
  [ -n "$d" ] && rs -a "$host:$P/src/$d/" "$out/b/$e/"
  ;;
cancel) r "bash $P/jobs/$(basename "${1:?}").sh host-cancel $(basename "$1")" ;;

# ---- buildbox side (this script, copied to ~/rsf-prove/jobs/<id>.sh) ----
host-start)
  id=$1 sha=$2 J=$HOME/$P/jobs
  umask 077
  rm -rf "${J:?}/$id" "$J/$id.rc"
  find "$J" -mindepth 1 -maxdepth 1 -mtime +3 -exec rm -rf {} +
  setsid nohup bash "$J/$id.sh" host-job "$id" "$sha" >"$J/$id.log" 2>&1 </dev/null &
  echo $! >"$J/$id.pid"
  ;;
host-rc) J=$HOME/$P/jobs; cat "$J/$1.rc" 2>/dev/null || { kill -0 "$(cat "$J/$1.pid")" 2>/dev/null && echo running || echo lost; } ;;
host-cancel) J=$HOME/$P/jobs; kill -TERM -- -"$(cat "$J/$1.work")" 2>/dev/null; kill -TERM "$(cat "$J/$1.pid")" 2>/dev/null; echo 130 >"$J/$1.rc" ;;
host-job)
  id=$1 sha=$2 H=$HOME/$P
  d=$H/jobs/$id
  mkdir -p "$d/sums"
  t=$(date +%s)
  exec 9>"$HOME/rsf-build/slot1.lock"
  flock 9
  echo "slotwait $(($(date +%s) - t))" >>"$d/times"
  fail() { echo "$1" >"$H/jobs/$id.rc"; exit "$1"; }
  [ -d "$H/src" ] || git -C "$H/repo.git" worktree add -q --detach ../src "$sha" || fail 2
  cd "$H/src" && git checkout -q -f --detach "$sha" || fail 2
  git -C "$H/repo.git" update-ref -d "refs/rr/$id"
  ln -sfn ../out out
  . tools/remote-host-lib.sh
  setsid bash "$H/jobs/$id.sh" host-work "$id" 9>&- &
  w=$!
  echo "$w" >"$H/jobs/$id.work"
  n=0
  while kill -0 "$w" 2>/dev/null; do
    [ $((n % 12)) = 0 ] && echo "$(date +%s) $(cut -d' ' -f1 /proc/loadavg) $(free -g | awk '/^Mem/ { print $7 }')G avail" >>"$d/load.txt"
    benched && { kill -STOP -- -"$w"; while benched; do sleep 5; done; kill -CONT -- -"$w"; }
    n=$((n + 1))
    sleep 5
  done
  wait "$w"
  echo $? >"$H/jobs/$id.rc"
  ;;
host-work)
  id=$1 H=$HOME/$P
  d=$H/jobs/$id
  export PATH=$HOME/.cargo/bin:$HOME/rsf-build/.cargo/bin:$PATH RUSTUP_TOOLCHAIN=1.99.0 CARGO_HOME=$HOME/rsf-build/.cargo \
    SCCACHE_DIR=$H/sccache SCCACHE_SERVER_PORT=4228 SCCACHE_CACHE_SIZE=10G RSF_RUSTC_SLOT=remote \
    RSF_REMOTE_HEAVY=$HOME/rsf-build/heavy.lock RSF_REMOTE_HEAVY_LOG=$d/heavy.log \
    RSF_RUSTNATIVE=$H/install/RustDedicated_Data/Plugins/libRustNative.so
  t=$(date +%s)
  SCCACHE_IDLE_TIMEOUT=900 sccache --start-server >/dev/null 2>&1
  # offline: crates come from the remote-build CARGO_HOME, never a download from here
  RSF_LTO=thin nice -n 10 cargo build --offline -q -j "${RREGRESS_CARGO_J:-6}" --profile sim -p replay >"$d/build.txt" 2>&1 || exit 3
  tools/det-build.sh "$PWD" "$PWD/target/sim/replay" >>"$d/build.txt" 2>&1
  target/sim/replay --build-info >"$d/build-info.json" 2>>"$d/build.txt"
  echo "build $(($(date +%s) - t))" >>"$d/times"
  mapfile -t ents <"$H/jobs/$id.entries"
  # no entries would be every entry
  [ ${#ents[@]} -gt 0 ] || exit 0
  t=$(date +%s)
  # this job is buildbox's one gate: no filtered-slot cap (replay regress/slot.rs)
  export RSF_GATE_HELD=1
  nice -n 10 target/sim/replay regress run --fresh -j "${RREGRESS_J:-6}" "${ents[@]}" >"$d/regress.txt" 2>&1
  . tools/rundir-lib.sh
  mapfile -t slow < <(awk '$1 == "ERROR" && /timed out/ { print $2 }' "$d/regress.txt")
  [ ${#slow[@]} = 0 ] || nice -n 10 target/sim/replay regress run --fresh -j 2 "${slow[@]}" >>"$d/regress.txt" 2>&1
  echo "regress $(($(date +%s) - t))" >>"$d/times"
  for e in "${ents[@]}"; do
    r=$(last_run_dir "$e" "$d/regress.txt")
    [ -n "$r" ] && [ -d "$r" ] && run_sums "$r" | sort >"$d/sums/$e.sums" && echo "$e $r" >>"$d/rundirs.txt"
  done
  exit 0
  ;;
*) sed -n '5,8p' "$0" >&2; exit 2 ;;
esac
