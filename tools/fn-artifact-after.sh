#!/usr/bin/env bash
# fn-check's artifact for the newest landed tip (docs/net/FN-CHECK.md): tools/fn-artifact.sh, one runner at a time.
# usage: tools/fn-artifact-after.sh <sha>   (vecstatus-after.sh starts it detached after each landing)
# Landings that queue up collapse: <sha> goes to out/fn-check/.want and returns at once when a runner is busy.
# Its own lock, not vecstatus's: that one waits in the idle class, an hour on a busy box (2026-12-13).
set -uo pipefail
[ $# = 1 ] || { sed -n '3p' "$0" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
d=$(dirname "$(git -C "$here" rev-parse --path-format=absolute --git-common-dir)")/out/fn-check
mkdir -p "$d" || exit 2
echo "$1" >"$d/.want.$$" && mv "$d/.want.$$" "$d/.want"
exec 8>"$d/.after.lock"
flock -n 8 || exit 0
last=
while want=$(cat "$d/.want") && [ "$want" != "$last" ]; do
  last=$want
  "${FN_ARTIFACT:-$here/fn-artifact.sh}" "$want" 8>&-
  # a build started by hand holds the artifact lock: after it
  [ $? != 75 ] || { flock "$d/.art.lock" true 8>&-; last=; }
done
exec 8>&-
# a tip written between the last read and the unlock found the lock still held
[ "$(cat "$d/.want")" = "$last" ] || exec "$0" "$(cat "$d/.want")"
