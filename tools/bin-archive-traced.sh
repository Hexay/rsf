#!/usr/bin/env bash
# Archives a commit's rsf-server vectors test built with RSF_TRACE_LOCALS='*' as out/bin/<sha>/vectors-traced, so
# tools/stepdiff.sh runs ours without a build (tools/traced-at.sh picks it). Built in its own worktree ../rf-traced:
# the env re-expands every rsf-server fn, which would thrash a shared build dir. Local only: remote-build doesn't
# forward RSF_TRACE_LOCALS. Gotcha: the binary reads data/oracle through the build worktree's CARGO_MANIFEST_DIR.
# usage: tools/bin-archive-traced.sh <sha>   (run inside a checkout; exit 0 archived, 1 not)
set -uo pipefail
[ $# = 1 ] || { sed -n '6p' "$0" >&2; exit 2; }
top=$(git rev-parse --show-toplevel) || exit 1
cd "$top" || exit 1
sha=$(git rev-parse --verify -q "$1^{commit}") || { echo "bin-archive-traced: no commit $1" >&2; exit 1; }
d=out/bin/$sha
[ -x "$d/vectors-traced" ] && { echo "bin-archive-traced: $d/vectors-traced"; exit 0; }
mkdir -p out/bin || exit 1
# one builder at a time: the worktree serves every call
exec 9>out/bin/.traced.lock
flock 9
[ -x "$d/vectors-traced" ] && { echo "bin-archive-traced: $d/vectors-traced"; exit 0; }
wt=$(dirname "$top")/rf-traced
if [ ! -d "$wt" ]; then
  git worktree add -q --detach "$wt" "$sha" && ln -s "$(readlink -f out)" "$wt/out" || exit 1
fi
git -C "$wt" checkout -q --detach "$sha" || exit 1
log=out/bin/$sha.traced.build.txt
(cd "$wt" && RSF_TRACE_LOCALS='*' REMOTE_SLOTS=0 nice -n 10 "$top/tools/locked.sh" build \
  cargo test -q -j 4 --profile sim -p rsf-server --test vectors --no-run --message-format=json) >"$log" 2>&1 ||
  { echo "bin-archive-traced: build of ${sha:0:10} failed in $wt ($log)" >&2; exit 1; }
exe=$(jq -r 'select(.reason == "compiler-artifact" and .target.name == "vectors" and .executable != null) | .executable' "$log" 2>/dev/null | tail -n 1)
[ -x "$exe" ] || { echo "bin-archive-traced: no vectors executable in $log" >&2; exit 1; }
mkdir -p "$d" || exit 1
if readelf -d "$exe" 2>/dev/null | grep 'NEEDED.*libsteam_api' >/dev/null; then
  so=$(cd "$wt" && "$top/tools/steam-lib.sh" target/sim) || { echo "bin-archive-traced: no libsteam_api.so in $wt" >&2; exit 1; }
  [ -e "$d/libsteam_api.so" ] || cp "$wt/$so" "$d/" || exit 1
fi
cp "$exe" "$d/vectors-traced.tmp.$$" && mv "$d/vectors-traced.tmp.$$" "$d/vectors-traced" || exit 1
echo "bin-archive-traced: $d/vectors-traced"
