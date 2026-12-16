#!/usr/bin/env bash
# Vector status per master tip: `VECTOR_CHECK_EMIT=1 tools/vector-check.sh` on <sha> in its own detached worktree
# ../rf-vecstatus, niced, idle lock class (docs/net/LOCKS.md § Queue order) →out/vectors-status/<sha>.json + <sha>.emit.json (porttags progress).
# Beside it, the tip's fn-check artifact (fn-artifact-after.sh); after it, that one's results against these (docs/net/FN-CHECK.md).
# usage: tools/vecstatus-after.sh <sha>  (fastgate.sh runs it detached after each landing; docs/net/replay/FASTGATE.md)
# Landings that queue up collapse: <sha> goes to out/vectors-status/.want and returns at once when a runner is busy;
# the runner then takes the newest .want, skipping the tips in between. Log: out/vectors-status/runs.log.
set -uo pipefail
[ $# = 1 ] || { sed -n '5p' "$0" >&2; exit 2; }
top=$(git -C "$(dirname "$0")" rev-parse --show-toplevel) || exit 2
base=$(dirname "$(git -C "$top" rev-parse --path-format=absolute --git-common-dir)")
d=$base/out/vectors-status
mkdir -p "$d" || exit 2
# a gate's priority, remote-slot ban and regress lease are its own
unset LOCK_PRIO REMOTE_SLOTS RSF_REGRESS_LEASE FG_LOCKED RSF_LTO
fa=$top/tools/fn-artifact-after.sh
[ -x "$fa" ] && { setsid nohup "$fa" "$1" >/dev/null 2>&1 </dev/null & }
echo "$1" >"$d/.want.$$" && mv "$d/.want.$$" "$d/.want"
exec 9>"$d/.run.lock"
flock -n 9 || exit 0
export LOCK_IDLE=1
wt=${VECSTATUS_WT:-$(dirname "$base")/rf-vecstatus}
log() { echo "$(date -Is) $*" >>"$d/runs.log"; }
last=
while want=$(cat "$d/.want") && [ "$want" != "$last" ]; do
  last=$want
  sha=$(git -C "$base" rev-parse -q --verify "$want^{commit}") || { log "bad sha $want"; continue; }
  [ -f "$d/$sha.emit.json" ] && continue
  [ -d "$wt" ] || (cd "$base" && tools/worktree-add.sh "$wt" --detach "$sha" >/dev/null) || { log "worktree $wt failed"; exit 1; }
  git -C "$wt" checkout -q -f --detach "$sha" || { log "checkout ${sha:0:9} failed"; continue; }
  t=$(date +%s)
  (cd "$wt" && VECTOR_CHECK_EMIT=${VECSTATUS_EMIT:-1} nice -n 19 "${VECSTATUS_CHECK:-tools/vector-check.sh}" "out/vecstatus/${sha:0:12}" >/dev/null 2>"$d/.err")
  log "${sha:0:9} rc=$? $(($(date +%s) - t))s $(tail -n 1 "$d/.err")"
  # the trend row (docs/oracle/BATCH.md § Trend)
  [ -f "$d/$sha.json" ] && { (cd "$wt" && nice -n 19 cargo run -q --profile sim -p porttags -- progress --systems --rev "$sha" \
    --history "$base/out/proof/history.tsv" >/dev/null 2>>"$d/.err") || log "${sha:0:9} history rc=$?"; }
  [ -f "$base/out/fn-check/art/$sha/ready" ] && { "$top/tools/fastloop/compare.sh" after "$sha" >/dev/null 2>&1 || log "${sha:0:9} fn-check compare rc=$? (out/fn-check/compare.tsv)"; }
  ls -dt "$base"/out/vecstatus/*/ 2>/dev/null | sed 's#/$##' | tail -n +6 | xargs -r "$base/tools/rm-out.sh"
done
exec 9>&-
# a tip written between the last read and the unlock found the lock still held
[ "$(cat "$d/.want")" = "$last" ] || exec "$0" "$(cat "$d/.want")"
