#!/usr/bin/env bash
# Build admission (docs/net/LOCKS.md § Admission): exit 3 while the build queue's live waiters number at least the
# build slots (BUILD_SLOTS local + REMOTE_SLOTS buildbox), else 0. Prints one line: `admit|full: N waiting, S slots`.
# usage: tools/build-admit.sh   (ADMIT_FORCE=1: always admit)
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
common=$(git -C "$root" rev-parse --path-format=absolute --git-common-dir 2>/dev/null) && root=$(dirname "$common")
slots=$((${BUILD_SLOTS:-4} + ${REMOTE_SLOTS:-1}))
n=0
for f in "$root"/out/.locks.queue/build/[0-2].*; do
  [ -e "$f" ] && kill -0 "${f##*.}" 2>/dev/null && n=$((n + 1))
done
if [ "$n" -ge "$slots" ] && [ -z "${ADMIT_FORCE:-}" ]; then
  echo "full: $n waiting, $slots slots"
  exit 3
fi
echo "admit: $n waiting, $slots slots"
