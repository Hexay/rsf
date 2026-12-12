#!/bin/sh
# Seed an agent/worktree CARGO_TARGET_DIR from the main tree's built profile in seconds: hard-linked
# deps/build (no disk cost), copied fingerprints, incremental skipped (most of the size).
# Usage: tools/seed-target.sh <profile dir: iter|sim|debug|release> <dest target dir>
set -eu
profile=$1
dest=$2
src=$(cd "$(dirname "$0")/.." && pwd)/target/$profile
[ -d "$src/deps" ] || { echo "no $src/deps: build $profile in the main tree first" >&2; exit 1; }
mkdir -p "$dest/$profile"
cp -rl "$src/deps" "$src/build" "$dest/$profile/"
# A rustc holding a hard-linked proc-macro dll locks the shared inode (main's relink then fails LNK1104).
for f in "$dest/$profile"/deps/*.dll; do
    [ -e "$f" ] && cp --remove-destination "$src/deps/${f##*/}" "$f"
done
cp -r "$src/.fingerprint" "$dest/$profile/"
echo "seeded $dest/$profile from $src"
