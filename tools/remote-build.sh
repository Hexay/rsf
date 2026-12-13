#!/usr/bin/env bash
# Runs one cargo command on buildbox and copies its executables back to where a local build puts them
# (target dir for bins, build dir deps/ for test executables; their paths go to stdout).
# usage: tools/remote-build.sh <cargo build|test|check|clippy|doc args…>   (inside a checkout)
#        tools/remote-build.sh --probe   (exit 0 = usable now)
# tools/locked.sh build routes cargo here for its remote slots (scheduler: see its header). Exit 74 =
# buildbox unreachable, benchmarking or full, nothing built; run standalone, that falls back to
# `tools/locked.sh build cargo …` with REMOTE_SLOTS=0. -j becomes RBUILD_JOBS (default 4).
# `cargo test` without --no-run builds there with --no-run and runs the copied test executables here
# (package dir as cwd, the TESTNAME filter then args after `--`, stop at the first failure unless --no-fail-fast, exit 101),
# so tests read the local out/ (buildbox's out/ subset RBUILD_DATA is only for physx builds). No
# doctests. RBUILD_COPY=0 skips the copy-back of other commands.
# Remote checkout: the local path itself when buildbox's /srv/agents/work is writable (baked paths
# such as CARGO_MANIFEST_DIR then match, so copied test executables find their data here), else
# ~/rsf-build/src/<checkout>, where copied test executables fail tests that read repo files.
set -uo pipefail
host=${RBUILD_HOST:-buildbox}
data=${RBUILD_DATA:-truth/26139947 physics/26139947 building/26139947 combat/26139947 climate/26139947 occlusion/26139947 plugins/26139947 physx/src ledger/26139947.json}
inst=${RSF_INSTALL:-/srv/agents/work/rust-builds/26139947}
here=$(cd "$(dirname "$0")" && pwd)
# one control socket per checkout, its master started from / so it never pins the slot (tools/rbuild-close.sh)
cm=${XDG_RUNTIME_DIR:-/tmp}/rbuild-$(basename "$(dirname "$here")")-%C
r() { (cd / && exec ssh -o ConnectTimeout=5 -o BatchMode=yes -o ServerAliveInterval=15 -o ControlMaster=auto -o ControlPath="$cm" -o ControlPersist=120 "$host" "$@"); }
# zstd -1: a 250 MB binary in 1.1 s vs 3.3 s raw; downloads are whole-file (-W): rsync's delta pass
# over a relinked binary took 162 s
# --timeout: a full buildbox disk (2026-12-12) hung a sync 2 h holding the remote slot; a timeout fails it to local
rs() { rsync --timeout=120 -z --compress-choice=zstd --compress-level=1 -e "ssh -o ConnectTimeout=5 -o BatchMode=yes -o ControlPath=$cm" "$@"; }
log() { echo "remote-build: $*" >&2; }
orig=("$@")
unavailable() {
  log "$1"
  [ -n "${RBUILD_SLOT:-}" ] || [ "${orig[0]:-}" = --probe ] && exit 74
  log "building locally"
  REMOTE_SLOTS=0 exec "$here/locked.sh" build cargo "${orig[@]}"
}
[ "${1:-}" = --probe ] && { cat "$here/remote-host-lib.sh" "$here/remote-build-host.sh" | r bash -s probe || unavailable "buildbox unavailable"; exit 0; }

top=$(git rev-parse --show-toplevel) || exit 2
wt=$(basename "$top")
# out/ files the build include!s (out/emit/rsf-io/*.rs): gitignored, so the tree sync misses them
for f in $(git -C "$top" grep -ohE 'include(_str|_bytes)?!\(concat!\(env!\("CARGO_MANIFEST_DIR"\), "(/\.\.)+/out/[^"]+"' -- '*.rs' |
  sed -E 's#.*/out/([^"]+)"$#\1#' | sort -u); do
  [ -e "$top/out/$f" ] && data+=" $f"
done
[ $# -gt 0 ] || { sed -n '4,5p' "$0" >&2; exit 2; }
sub=$1
shift
case $sub in build | test | check | clippy | doc) ;; *) unavailable "cargo $sub stays local" ;; esac
args=() targs=() copy=1 no_run= nff= run_here= filter=() manifest=$top/Cargo.toml
# cargo flags taking a separate value: that value is no TESTNAME
valued=" -p --package --exclude --test --bench --bin --example -F --features --target --target-dir --profile --manifest-path --message-format --color --config -Z "
while [ $# -gt 0 ]; do
  case $1 in
    -j | --jobs) shift 2; continue ;;
    -j* | --jobs=*) shift; continue ;;
    --no-run) no_run=1 ;;
    --no-fail-fast) nff=1 ;;
    --) targs=("${@:2}"); break ;;
  esac
  # a separate workspace (tools/mono-oracle): buildbox's checkout lives elsewhere, so the path goes over relative to it
  case $1 in
    --manifest-path) manifest=$(realpath -m "${2:-}"); args+=("$1" "${manifest#"$top"/}"); shift 2; continue ;;
    --manifest-path=*) manifest=$(realpath -m "${1#*=}"); args+=(--manifest-path "${manifest#"$top"/}"); shift; continue ;;
  esac
  case $valued in *" $1 "*) args+=("$1" "${2:-}"); shift 2; continue ;; esac
  [ "$sub" = test ] && [[ $1 != -* ]] && [ ${#filter[@]} = 0 ] && filter=("$1")
  args+=("$1")
  shift
done
# run from inside a separate workspace (cd tools/mono-oracle): buildbox runs cargo at the checkout root, so name it
if [ "$manifest" = "$top/Cargo.toml" ] && ws=$(cargo locate-project -q --workspace --message-format plain) && [ "$ws" != "$manifest" ]; then
  manifest=$ws
  args=(--manifest-path "${manifest#"$top"/}" "${args[@]}")
fi
case $sub/$no_run in check/* | clippy/* | doc/*) copy=0 ;; esac
[ "${RBUILD_COPY:-1}" = 0 ] && copy=0
if [ "$sub/$no_run" = test/ ]; then
  run_here=1 copy=1
  args+=(--no-run)
  # the executables run here never see cargo's argv: hand them the TESTNAME too
  targs=("${filter[@]}" "${targs[@]}")
elif [ ${#targs[@]} -gt 0 ]; then
  args+=(-- "${targs[@]}")
fi
# a crate excluded from the root workspace (rsf-physx) builds into its own target dir, here and there
meta=$(cargo metadata -q --format-version 1 --no-deps --manifest-path "$manifest") || exit 2
wsrel=$(python3 -I -c 'import json,sys; print(json.load(sys.stdin)["workspace_root"])' <<<"$meta")
wsrel=${wsrel#"$top"}
tdir=$(python3 -I -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])' <<<"$meta")
bdir=$(python3 -I -c 'import json,sys; d=json.load(sys.stdin); print(d.get("build_directory") or d["target_directory"])' <<<"$meta")
# tests: the cargo argv buildbox would get, and where the executables would land; no ssh
[ -n "${RBUILD_DRY_ARGS:-}" ] && { printf '%s\n' "$sub ${args[*]}" "$tdir" "$bdir" "data: $data"; exit 0; }
dirty=$([ -n "$(git -C "$top" status --porcelain --untracked-files=no)" ] && echo true || echo false)
id=$wt.$(date +%s%N)
mb() { awk '/^Total bytes (sent|received)/ {gsub(",", "", $4); s += $4} END {printf "%.1f", s / 1e6}' "$@"; }

t0=$(date +%s.%N)
list=$(mktemp)
trap 'rm -f "$list" "$list".*' EXIT
(cd "$top" && { git ls-files -z; git ls-files -z -o --exclude-standard; }) >"$list"
dir=$(r "d=rsf-build/src/$wt; [ -w ${top%/*} ] && d=$top; mkdir -p \$d \${d%/*}/rust-builds/26139947 rsf-build/data && touch \$d && echo \$d") ||
  unavailable "buildbox unreachable"
host_sh="bash $dir/tools/remote-build-host.sh"
rs -a --from0 --files-from="$list" --delete-missing-args --stats "$top/" "$host:$dir/" >"$list.up" &&
  rs -a "$list" "$host:$dir.files" &&
  # shellcheck disable=SC2086
  (cd "$top/out" && rs -aR --delete --stats $data "$host:rsf-build/data/") >>"$list.up" &&
  rs -aR --stats "$inst/./cfg/ai" "$inst/./RustDedicated_Data/Plugins/libRustNative.so" \
    "$host:${dir%/*}/rust-builds/26139947/" >>"$list.up" || unavailable "sync failed"
t1=$(date +%s.%N)
r "${RSF_LTO:+RSF_LTO=$RSF_LTO }$host_sh $(printf '%q ' start "$id" "$dir" "$(git -C "$top" rev-parse HEAD)" "$dirty" "${REMOTE_SLOTS:-1}" "$sub" \
  --message-format=json-render-diagnostics -j "${RBUILD_JOBS:-4}" "${args[@]}")" || unavailable "buildbox would not start the job"
cancel() { r "$host_sh cancel $id" </dev/null; }
trap 'cancel; exit 130' INT TERM HUP
# only this process holds the fifo's write end, so the host's `wait` sees EOF however we die (remote-build-host.sh header).
# Gotcha: its own connection, not the mux: a SIGKILLed mux client leaves the master's channel (and the job) open.
mkfifo "$list.hb" && exec 4<>"$list.hb" || exit 2
attach() { ssh -o ConnectTimeout=5 -o BatchMode=yes -o ServerAliveInterval=15 "$host" "$host_sh wait $id $*" <"$list.hb" 4>&-; }
attach
rc=$?
# ssh dropped (255): the job runs on; reattach a few times before calling it lost
for _ in 1 2 3; do
  [ $rc = 255 ] || break
  sleep 5
  attach new
  rc=$?
done
[ $rc = 255 ] || [ $rc = 74 ] && { cancel; unavailable "buildbox job lost (rc $rc)"; }
t2=$(date +%s.%N)
n=0
: >"$list.down"
if [ $rc = 0 ] && [ $copy = 1 ]; then
  rs "$host:rsf-build/jobs/$id.exe" "$list.exe" && rs "$host:rsf-build/jobs/$id.steam" "$list.steam" ||
    { log "fetching the executable list failed"; exit 1; }
  # an absolute path is one outside the target dir we fetch from (fix-thrown's rsf-physx build, 2026-12-08)
  grep -q '^/' "$list.exe" && { log "built outside $dir$wsrel/target, not fetched: $(grep '^/' "$list.exe" | head -n 3 | paste -sd' ')"; exit 1; }
  grep '/deps/' "$list.exe" >"$list.deps"
  grep -v '/deps/' "$list.exe" >"$list.bins"
  src=$host:$dir$wsrel/target/
  mkdir -p "$tdir" "$bdir"
  rs -aW --files-from="$list.bins" --stats "$src" "$tdir/" >"$list.down" &&
    rs -aW --files-from="$list.deps" --stats "$src" "$bdir/" >>"$list.down" || { log "fetching the executables from $src failed"; exit 1; }
  # libsteam_api.so beside every copied executable (they load it from $ORIGIN)
  while read -r s; do
    p=${s%%/*}
    [ -s "$list.bins" ] && { rs -a "$src$s" "$tdir/$p/" || exit 1; }
    [ -s "$list.deps" ] && { rs -a "$src$s" "$bdir/$p/deps/" || exit 1; }
  done <"$list.steam"
  n=$(wc -l <"$list.exe")
  [ -z "$run_here" ] && sed "s#^#$bdir/#" "$list.deps" && sed "s#^#$tdir/#" "$list.bins"
fi
log "$(awk -v a="$t0" -v b="$t1" -v c="$t2" -v d="$(date +%s.%N)" 'BEGIN {printf "sync %.1fs, cargo %.1fs, fetch %.1fs", b - a, c - b, d - c}'),\
 up $(mb "$list.up") MB, $n executables down $(mb "$list.down") MB, rc $rc"
[ -n "$run_here" ] && [ $rc = 0 ] || exit $rc
rs "$host:rsf-build/jobs/$id.man" "$list.man" || exit 1
while read -r p; do LD_LIBRARY_PATH=$bdir/${p%%/*}/deps${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}; done <"$list.steam"
export LD_LIBRARY_PATH
while read -r -u 3 exe pkg; do
  case $exe in */deps/*) ;; *) continue ;; esac
  echo "     Running $bdir/$exe" >&2
  (cd "$top/$pkg" && CARGO_MANIFEST_DIR=$PWD exec "$bdir/$exe" "${targs[@]}") || { rc=101; [ -n "$nff" ] || break; }
done 3<"$list.man"
exit $rc
