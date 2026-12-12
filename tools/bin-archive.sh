#!/usr/bin/env bash
# Archives a clean replay build as out/bin/<its commit>/ (replay, libsteam_api.so when it links it, build.json; the
# layout of tools/replay-at.sh and botfarm archive), then prunes the archive (tools/bin-prune.sh).
# Gotcha: not `botfarm archive`: target/sim/botfarm may predate its prune's removal and evict a wave head.
# usage: tools/bin-archive.sh <replay exe>   (run inside a checkout; exit 0 archived and pruned, 2 not archived, 3 prune failed)
set -uo pipefail
[ $# = 1 ] || { sed -n '5p' "$0" >&2; exit 2; }
exe=$(realpath "$1") || exit 2
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
info=$("$exe" --build-info 2>/dev/null) || { echo "bin-archive: $exe --build-info failed" >&2; exit 2; }
sha=$(jq -r '.commit // empty' <<<"$info")
[ -n "$sha" ] && [ "$(jq -r .dirty <<<"$info")" = false ] || { echo "bin-archive: $exe is a dirty or unstamped build: not archived" >&2; exit 2; }
d=out/bin/$sha
# a replay-at rebuild of this commit (thin builds aren't byte-reproducible) gives way: the wave seeds are keyed by these bytes
if ! cmp -s "$exe" "$d/replay"; then
  mkdir -p "$d" || exit 1
  lib=$(dirname "$exe")/libsteam_api.so
  if readelf -d "$exe" 2>/dev/null | grep 'NEEDED.*libsteam_api' >/dev/null && [ -f "$lib" ]; then cp "$lib" "$d/" || exit 1; fi
  cp "$exe" "$d/replay.tmp.$$" && mv "$d/replay.tmp.$$" "$d/replay" || exit 1
  printf '{"commit":"%s","profile":"%s","archived":%s,"from":"%s"}' "$sha" "$(jq -r '.profile // "sim"' <<<"$info")" "$(date +%s)" "$exe" >"$d/build.json"
  echo "bin-archive: $d/replay"
fi
# det entries' child (tools/det-build.sh), the same commit's
if [ -x "$exe-physx" ] && ! cmp -s "$exe-physx" "$d/replay-physx"; then
  cp "$exe-physx" "$d/replay-physx.tmp.$$" && mv "$d/replay-physx.tmp.$$" "$d/replay-physx" || exit 1
  echo "bin-archive: $d/replay-physx"
fi
# HEAD = the wave's ratchet commit (data/regress only on top of the built merge): out/bin/<HEAD> links to the archive,
# so the literal out/bin/<master>/replay path works and bin-prune keeps it as that wave's head
head=$(git rev-parse HEAD)
if [ "$head" != "$sha" ] && [ ! -e "out/bin/$head" ] && git merge-base --is-ancestor "$sha" "$head" 2>/dev/null &&
  git diff --quiet "$sha" "$head" -- $(tools/replay-at.sh --inputs); then
  ln -sfn "$sha" "out/bin/.$head.$$" && mv -T "out/bin/.$head.$$" "out/bin/$head" && echo "bin-archive: out/bin/${head:0:9} -> ${sha:0:9}"
fi
tools/bin-prune.sh | grep -v '^kept ' | tail -n 4
rc=${PIPESTATUS[0]}
[ -x "$d/replay" ] || { echo "bin-archive: $d/replay is gone after the prune" >&2; exit 2; }
[ "$rc" = 0 ] || { echo "bin-archive: archived, but tools/bin-prune.sh exited $rc" >&2; exit 3; }
