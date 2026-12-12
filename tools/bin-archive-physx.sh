#!/usr/bin/env bash
# Archives a commit's physx replay as the sibling out/bin/<sha>/replay-physx (det runs always use physx; fix-det's pin
# loop looks for <bin>-physx): tools/replay-at.sh's out/bin/<commit>+rsf-server_physx build, reflink-copied.
# usage: tools/bin-archive-physx.sh <sha>   (run inside a checkout, after tools/bin-archive.sh made out/bin/<sha>; exit 0 archived, 1 not)
# Gotcha: the child must carry replay's own commit (tools/replay/src/det/mod.rs physx_exe), not <sha>'s: a wave's
# <sha> is its ratchet head, linked to the built merge; a mismatch left every det entry without a cache key (2026-12-10)
set -uo pipefail
[ $# = 1 ] || { sed -n '4p' "$0" >&2; exit 2; }
top=$(git rev-parse --show-toplevel) || exit 1
cd "$top" || exit 1
d=out/bin/$1
[ -d "$d" ] || { echo "bin-archive-physx: $d missing (tools/bin-archive.sh first)" >&2; exit 1; }
commit() { "$1" --build-info 2>/dev/null | jq -r '.commit // empty'; }
c=$(commit "$d/replay")
[ -n "$c" ] || { echo "bin-archive-physx: $d/replay has no build-info commit" >&2; exit 1; }
if [ -x "$d/replay-physx" ] && [ "$(commit "$d/replay-physx")" = "$c" ]; then
  echo "bin-archive-physx: $d/replay-physx already ${c:0:9}'s"
  exit 0
fi
px=$(REPLAY_AT_FEATURES=rsf-server/physx tools/replay-at.sh "$c") || exit 1
cp --reflink=auto "$px" "$d/replay-physx.tmp.$$" && mv "$d/replay-physx.tmp.$$" "$d/replay-physx" || exit 1
echo "bin-archive-physx: $d/replay-physx"
