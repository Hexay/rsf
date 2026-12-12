#!/usr/bin/env bash
# Prints the path of a sim replay binary for a commit: the archive out/bin/<sha>/replay (merge-wave
# --push / merge-verify archive every pushed master), else the nearest archived first-parent ancestor
# with the same binary inputs, else builds it once in a build worktree and archives it.
# usage: [REPLAY_AT_FEATURES=rsf-server/physx] tools/replay-at.sh <commit-ish>   (run in a checkout; build log:
#        out/bin/<key>.build.txt; key = <sha>, or <sha>+<features with / as _> for a feature build)
# Baselines ("master's numbers", A/B against a merge base) should come from here, not a private build.
# REPLAY_AT_SLOTS (default 2) builds run at once, slot k in worktree ../rf-bisect (k=1) or ../rf-bisect<k>,
# each through tools/locked.sh build, buildbox first (its REMOTE_SLOTS bound them too), else a free local slot.
set -uo pipefail
[ $# = 1 ] || { sed -n '5p' "$0" >&2; exit 2; }
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
BIN_PATHS=(crates tools/replay tools/capdiff Cargo.lock Cargo.toml rust-toolchain.toml)
# --inputs: the binary's input paths, for callers that compare two commits' binaries (ab-bytes.sh)
[ "$1" = --inputs ] && { echo "${BIN_PATHS[*]}"; exit 0; }
sha=$(git rev-parse "$1^{commit}") || exit 2
feat=${REPLAY_AT_FEATURES:-}
sfx=${feat:++${feat//\//_}}

# det entries at $sha run <archive>/replay-physx (tools/det-build.sh), so an archive without one is incomplete
# a physx key's replay is that child already: building another was one wasted physx build per call (2026-12-10)
det=
[[ $feat == *rsf-server/physx* ]] || ! git grep -q '^\[replay\.det\]' "$sha" -- data/regress 2>/dev/null || det=1
complete() { [ -x "$1/replay" ] && { [ -z "$det" ] || [ -x "$1/replay-physx" ]; }; }

archived() { # the archive for $1, or for an ancestor whose binary inputs are identical
  local s=$1
  for _ in $(seq 0 12); do
    complete "out/bin/$s$sfx" && { touch "out/bin/$s$sfx/.used"; echo "out/bin/$s$sfx/replay"; return 0; }
    git diff --quiet "$s^" "$s" -- "${BIN_PATHS[@]}" 2>/dev/null || return 1
    s=$(git rev-parse "$s^")
  done
  return 1
}

archived "$sha" && exit 0
key=$sha$sfx
mkdir -p "out/bin/$key"
# no half archive: a call that ends without out/bin/<key>/replay removes the dir (lock file included)
trap '[ -x "out/bin/$key/replay" ] || "$top/tools/rm-out.sh" "out/bin/$key" >/dev/null' EXIT
# one build per key: a second caller waits here, then finds the archive
exec 9>"out/bin/$key/.replay-at.lock"
flock 9
archived "$sha" && exit 0
# Gotcha: a slot's worktree serves every caller; its lock keeps checkout+build+copy atomic (slot 1's is the
# pre-slot lock file, so older copies of this script still exclude it)
slot=
while [ -z "$slot" ]; do
  for ((k = 1; k <= ${REPLAY_AT_SLOTS:-2}; k++)); do
    l=out/bin/.replay-at$([ $k = 1 ] || echo $k).lock
    exec 8>"$l"
    flock -n 8 && { slot=$k; break; }
    exec 8>&-
  done
  [ -n "$slot" ] || sleep 5
done
archived "$sha" && exit 0
wt=$(dirname "$top")/rf-bisect$([ "$slot" = 1 ] || echo "$slot")
if [ ! -d "$wt" ]; then
  git worktree add -q --detach "$wt" "$sha" && ln -s "$(readlink -f out)" "$wt/out" || exit 1
fi
git -C "$wt" checkout -q --detach "$sha" || exit 1
log=out/bin/$key.build.txt
# buildbox first, else a free local slot: since the local heavy lock (f488f3ad0) a local build can no
# longer starve a merge build the way it did wave 97 (~7 to 68 min)
(cd "$wt" && RSF_LTO=thin RBUILD_PREFER=${REPLAY_AT_PREFER:-remote} nice -n 10 "$top/tools/locked.sh" build cargo build -q -j 4 --profile sim -p replay ${feat:+--features "$feat"}) >"$log" 2>&1 ||
  { echo "replay-at: build of ${sha:0:10} failed in $wt ($log)" >&2; exit 1; }
# a waiter's lock may outlive a failed builder's dir removal
mkdir -p "out/bin/$key" || exit 1
# `-p replay` alone builds without the steam feature; copy the lib only when the binary links it
if readelf -d "$wt/target/sim/replay" 2>/dev/null | grep 'NEEDED.*libsteam_api' >/dev/null; then
  so=$(cd "$wt" && "$top/tools/steam-lib.sh" target/sim) ||
    { echo "replay-at: ${sha:0:10}'s replay links libsteam_api.so but the build has none ($wt)" >&2; exit 1; }
  cp "$wt/$so" "out/bin/$key/" || exit 1
fi
# before replay lands: a waiter takes the archive once replay is there; a failure leaves replay-physx.failed
[ -n "$det" ] && (cd "$wt" && RSF_LTO=thin RBUILD_PREFER=${REPLAY_AT_PREFER:-remote} "$top/tools/det-build.sh" "$wt" "$top/out/bin/$key/replay")
cp "$wt/target/sim/replay" "out/bin/$key/replay.tmp" && mv "out/bin/$key/replay.tmp" "out/bin/$key/replay" || exit 1
printf '{"commit":"%s","profile":"sim","features":"%s","archived":%s,"from":"%s"}' "$sha" "$feat" "$(date +%s)" "$wt/target/sim/replay" >"out/bin/$key/build.json"
echo "out/bin/$key/replay"
