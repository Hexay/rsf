#!/usr/bin/env bash
# Per-entry replay cost across commits: builds each sha's sim replay in a scratch worktree (one build
# at a time, nice, -j 4), then times each entry once per binary (iteration-speed-2026-11-18-entry.sh).
# usage: research/iteration-speed-2026-11-18-ab.sh <scratch-worktree> <scratch-dir> "<sha…>" <entry…>
# Uses out/bin/<sha>/replay when archived. Run while the box is quiet-ish; compare user= (CPU) first.
set -uo pipefail
wt=$1 s=$2 shas=$3; shift 3
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$s/bins"
for sha in $shas; do
  b=$s/bins/$sha
  [ -x "$b" ] && continue
  if [ -x "/srv/agents/work/rustframework/out/bin/$(git -C "$wt" rev-parse "$sha")/replay" ]; then
    cp "/srv/agents/work/rustframework/out/bin/$(git -C "$wt" rev-parse "$sha")/replay" "$b"; continue
  fi
  git -C "$wt" checkout -q --detach "$sha" || exit 1
  (cd "$wt" && nice -n 10 cargo build -q -j 4 --profile sim -p replay) >"$s/build-$sha.log" 2>&1 || { echo "build $sha failed"; exit 1; }
  cp "$wt/target/sim/replay" "$b"
done
cd "$wt" || exit 2
for e in "$@"; do
  for sha in $shas; do
    printf '%s ' "$sha"
    REGRESS_SRC=/srv/agents/work/rustframework/out/regress "$here/iteration-speed-2026-11-18-entry.sh" "$s/bins/$sha" "$e" "$s/run-$sha"
  done
done
