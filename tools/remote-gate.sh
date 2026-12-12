#!/usr/bin/env bash
# Runs a full ab-bytes.sh A/B on buildbox: tools/locked.sh gate's remote slot (its header; research/speed/remote-gate.md).
# usage: tools/remote-gate.sh --probe   (exit 0 = usable now; a refusal's reason is logged to out/.locks.log)
#        tools/remote-gate.sh <replay-A> <replay-B> <entry>…   (ab-bytes.sh, given AB_REMOTE=1; AB_OUT required)
# Both sides of every entry replay there, so no verdict mixes hosts (12/12 entries byte-equal across the two,
# research/speed/remote-gate.md § Cross-host bytes). Each job first syncs, --delete, the requester's data/, the
# out/ bakes, the entries' pins and ab-cache dirs, both binaries and vanilla's .so (into ~/rsf-gate/native only).
# Cache keys are the requester's (AB_KEYS), taken before and after the sync: a bake that moved meanwhile (a wave's
# truth install) means sync again. Back: AB_OUT's report/summary/regress logs and DIFF/ERROR run dirs, and the new
# out/ab-cache files. Exit 74 = unusable, nothing replayed (locked.sh queues for a local slot); else ab-bytes.sh's.
set -uo pipefail
host=${RGATE_HOST:-buildbox}
here=$(cd "$(dirname "$0")" && pwd)
# per checkout, master started from / (tools/rbuild-close.sh)
cm=${XDG_RUNTIME_DIR:-/tmp}/rgate-$(basename "$(dirname "$here")")-%C
r() { (cd / && exec ssh -o ConnectTimeout=5 -o BatchMode=yes -o ServerAliveInterval=15 -o ControlMaster=auto -o ControlPath="$cm" -o ControlPersist=120 "$host" "$@"); }
# rsync 24 (a source file vanished: another run's ab-cache temp, renamed away) isn't a failed sync; the key
# re-check after the sync catches an input that changed meanwhile
rs() { rsync --timeout=120 -z --compress-choice=zstd --compress-level=1 -e "ssh -o ConnectTimeout=5 -o BatchMode=yes -o ControlPath=$cm" "$@"; local rc=$?; [ $rc = 24 ] && rc=0; return $rc; }
top=$(git -C "$here" rev-parse --show-toplevel) || exit 2
ll=$(realpath -m "$top/out/.locks.log")
# unavailable <reason>: logged as `rgate-down <epoch> <tree> <reason>`
unavailable() {
  echo "rgate-down $(date +%s) $(basename "$top") $1" >>"$ll"
  echo "remote-gate: $1" >&2
  exit 74
}
if [ "${1:-}" = --probe ]; then
  why=$(cat "$here/remote-host-lib.sh" "$here/remote-gate-host.sh" | r bash -s probe 2>&1) || unavailable "${why:-buildbox unreachable}"
  exit 0
fi
[ $# -ge 3 ] && [ -n "${AB_OUT:-}" ] || { sed -n '4p' "$0" >&2; exit 2; }
a=$1 b=$2
shift 2
cd "$top" || exit 2
id=$(basename "$top").$(date +%s%N)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mb() { awk '/^Total bytes (sent|received)/ {gsub(",", "", $4); s += $4} END {printf "%.0f", s / 1e6}' "$@"; }
G=rsf-gate T=rsf-gate/tree
# without RSF_LTO, as ab-bytes.sh keys
keys() { (cd "$src" && env -u RSF_LTO "$a" regress key "$@" 2>/dev/null >"$tmp/keys/key_a"; env -u RSF_LTO "$b" regress key "$@" 2>/dev/null >"$tmp/keys/key_b"); }
# ab-bytes.sh's queue-time data/ snapshot (AB_TREE), else this checkout's
src=${AB_TREE:-.}
bakes=(truth physics building combat climate occlusion ledger nav)
so=${RSF_RUSTNATIVE:-/srv/agents/work/rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so}
cached=()
for e in "$@"; do [ -d "out/ab-cache/$e" ] && cached+=("$e"); done
sync() {
  local sa sb
  sa=$(sha256sum <"$a" | cut -c1-16) sb=$(sha256sum <"$b" | cut -c1-16)
  r "mkdir -p $G/bin/$sa $G/bin/$sb $G/native $T/tools $T/data $T/out/regress $T/out/ab-cache $G/jobs/$id.keys" || return 1
  rs -a --ignore-existing --stats "$a" "$host:$G/bin/$sa/replay" >"$tmp/up" &&
    rs -a --ignore-existing --stats "$b" "$host:$G/bin/$sb/replay" >>"$tmp/up" &&
    # det entries run <replay>-physx beside it (det/mod.rs physx_exe), rebuilt apart from it: not --ignore-existing
    { [ ! -x "$a-physx" ] || rs -a --stats "$a-physx" "$host:$G/bin/$sa/replay-physx" >>"$tmp/up"; } &&
    { [ ! -x "$b-physx" ] || rs -a --stats "$b-physx" "$host:$G/bin/$sb/replay-physx" >>"$tmp/up"; } &&
    rs -a --stats "$so" "$host:$G/native/libRustNative.so" >>"$tmp/up" &&
    rs -a --delete --stats "$src/data/" "$host:$T/data/" >>"$tmp/up" &&
    rs -a --stats tools/ab-bytes.sh tools/rm-out.sh tools/remote-host-lib.sh tools/remote-gate-host.sh "$host:$T/tools/" >>"$tmp/up" &&
    (cd out && rs -a --delete --exclude='*-shm' --exclude='*.lock' --stats "${bakes[@]}" "$host:$T/out/") >>"$tmp/up" &&
    # run dirs (last-*) are the remote's own: excluded, so --delete keeps them
    (cd out/regress && rs -a --delete --exclude='last-*' --exclude=cache --exclude=.lease --exclude='coverage.json.*' \
      --stats "$@" "$host:$T/out/regress/") >>"$tmp/up" &&
    { [ ${#cached[@]} = 0 ] || (cd out/ab-cache && rs -a --delete --exclude='.*' --stats "${cached[@]}" "$host:$T/out/ab-cache/") >>"$tmp/up"; } &&
    rs -a "$tmp/keys/" "$host:$G/jobs/$id.keys/" &&
    echo "$G/bin/$sa/replay $G/bin/$sb/replay" >"$tmp/bins"
}
t0=$(date +%s)
mkdir -p "$tmp/keys"
[ "${AB_CACHE:-1}" = 0 ] || keys "$@"
for try in 1 2 3; do
  sync "$@" || unavailable "sync failed"
  [ "${AB_CACHE:-1}" = 0 ] && break
  cp "$tmp/keys/key_a" "$tmp/ka" && cp "$tmp/keys/key_b" "$tmp/kb" && keys "$@"
  cmp -s "$tmp/ka" "$tmp/keys/key_a" && cmp -s "$tmp/kb" "$tmp/keys/key_b" && break
  [ "$try" = 3 ] && unavailable "inputs kept changing during the sync"
  echo "remote-gate: inputs changed during the sync; again" >&2
done
read -r ra rb <"$tmp/bins"
t1=$(date +%s)
rh=$(r 'echo $HOME') || unavailable "buildbox unreachable"
hsh="bash $T/tools/remote-gate-host.sh"
# AB_FULL_OK: the host's ab-bytes runs the full-A/B guard too
envs="AB_J=${AB_J:-4} AB_CACHE=${AB_CACHE:-1} AB_KEEP_RUNS=${AB_KEEP_RUNS:-} AB_FULL_OK=${AB_FULL_OK:-} AB_KEYS=$rh/$G/jobs/$id.keys"
[ "${AB_CACHE:-1}" = 0 ] && envs="AB_J=${AB_J:-4} AB_CACHE=0 AB_KEEP_RUNS=${AB_KEEP_RUNS:-} AB_FULL_OK=${AB_FULL_OK:-}"
why=$(r "$envs $hsh $(printf '%q ' start "$id" "$rh/$ra" "$rh/$rb" "$@")" 2>&1) || unavailable "start: ${why:-buildbox unreachable}"
cancel() { r "$hsh cancel $id" </dev/null; }
trap 'cancel; rm -rf "$tmp"; exit 130' INT TERM HUP
# the host's `wait` sees EOF on this fifo however we die (tools/remote-host-lib.sh attach_wait)
mkfifo "$tmp/hb" && exec 4<>"$tmp/hb" || exit 2
rk=$rh/$G/ab/$id
attach() { ssh -o ConnectTimeout=5 -o BatchMode=yes -o ServerAliveInterval=15 "$host" "$hsh wait $id $*" <"$tmp/hb" 4>&- | sed -u "s#$rk#$AB_OUT#g"; }
attach
rc=${PIPESTATUS[0]}
for _ in 1 2 3; do
  [ "$rc" = 255 ] || break
  sleep 5
  attach new
  rc=${PIPESTATUS[0]}
done
[ "$rc" = 255 ] || [ "$rc" = 74 ] && { cancel; echo "rgate-lost $(date +%s) $(basename "$top") $id rc=$rc" >>"$ll"; echo "remote-gate: job lost (rc $rc)" >&2; exit 1; }
t2=$(date +%s)
mkdir -p "$AB_OUT"
rs -a --stats "$host:$G/ab/$id/" "$AB_OUT/" >"$tmp/down" || { echo "remote-gate: fetching $rk failed" >&2; exit 1; }
for f in "$AB_OUT"/*.txt "$AB_OUT"/*.diff; do [ -f "$f" ] && sed -i "s#$rk#$AB_OUT#g" "$f"; done
[ "${AB_CACHE:-1}" = 0 ] || (cd out/ab-cache && rs -a --ignore-existing --stats "${@/#/$host:$T/out/ab-cache/}" ./) >>"$tmp/down" 2>/dev/null
r "rm -rf $G/ab/$id $G/jobs/$id.keys" </dev/null
echo "rgate $(date +%s) $(basename "$top") $id sync=$((t1 - t0))s run=$((t2 - t1))s fetch=$(($(date +%s) - t2))s up=$(mb "$tmp/up")MB down=$(mb "$tmp/down")MB entries=$# rc=$rc" >>"$ll"
exit "$rc"
