#!/usr/bin/env bash
# One background chain from a finished fix to a queued push: merge origin/master, quickcheck, prepush, push, fast gate.
# Its last line (`SHIP …` or `SHIP-STOP <why>`), also appended to out/ship.log, is the one message for main.
# usage: tools/ship.sh [--vector] [--dry]   (in the branch's worktree, backgrounded; --dry stops before prepush)
# --vector: a fn-local change proven by vectors (docs/net/VECTOR-LINE.md): `porttags fnlocal` must accept the diff,
# and each changed port fn must pass its vectors.
# While out/fastgate/enabled exists, the push queues itself (docs/net/replay/FASTGATE.md); a re-push keeps its place.
set -uo pipefail
dry= vec=
for a in "$@"; do
  case $a in --dry) dry=1 ;; --vector) vec=1 ;; *) sed -n '4p' "$0" >&2; exit 2 ;; esac
done
root=$(git rev-parse --show-toplevel) || exit 2
cd "$root" || exit 2
br=$(git symbolic-ref --short -q HEAD) || { echo "ship: detached HEAD" >&2; exit 2; }
[ "$br" != master ] || { echo "ship: on master" >&2; exit 2; }
log=out/ship/${br//\//_}
mkdir -p "$log" || exit 2
t0=$(date +%s)
say() { echo "[$(($(date +%s) - t0))s] $*"; }
# end <SHIP|SHIP-STOP|SHIP-DRY> <text>
end() {
  local l
  l="$(date -Is) $1 $br $(git rev-parse --short=9 HEAD) [$(($(date +%s) - t0))s] ${*:2}"
  echo "$l" >>out/ship.log
  echo "$l"
  [ "$1" = SHIP-STOP ] && exit 1
  exit 0
}
[ -z "$(git status --porcelain --untracked-files=no)" ] || end SHIP-STOP "uncommitted changes"
git fetch -q origin || end SHIP-STOP "fetch failed"
self=$(git hash-object tools/ship.sh)
if ! git merge -q --no-edit origin/master >"$log/merge.txt" 2>&1; then
  git merge --abort 2>/dev/null
  end SHIP-STOP "merging origin/master conflicts ($log/merge.txt)"
fi
say "merged origin/master"
# gotcha: bash keeps running the pre-merge script, so master's new steps would skip this ship
if [ "$(git hash-object tools/ship.sh)" != "$self" ] && [ -z "${SHIP_REEXEC:-}" ]; then
  say "the merge changed tools/ship.sh: running the merged one"
  SHIP_REEXEC=1 exec tools/ship.sh "$@"
fi
say "quickcheck"
QUICKCHECK_CLIPPY=0 tools/quickcheck.sh >"$log/quickcheck.txt" 2>&1 ||
  end SHIP-STOP "quickcheck: $(grep -m1 -E 'FAIL' "$log/quickcheck.txt" | cut -c1-200) ($log/quickcheck.txt)"

stop1() { grep -m1 '^fnlocal: STOP ' "$log/fnlocal.txt" | sed 's/^fnlocal: STOP //' | cut -c1-240; }
if [ -n "$vec" ]; then
  pt=$(tools/porttags-build.sh 2>"$log/porttags-build.txt") || end SHIP-STOP "--vector: porttags didn't build ($log/porttags-build.txt)"
  "$pt" fnlocal >"$log/fnlocal.txt" 2>&1; rc=$?
  [ $rc = 3 ] && end SHIP-STOP "--vector: no port fn changed: nothing for vectors to prove; ship without --vector"
  [ $rc = 0 ] || end SHIP-STOP "--vector: not fn-local: $(stop1) ($log/fnlocal.txt)"
fi
[ -z "$dry" ] || end SHIP-DRY "would prepush${vec:+, run the vectors} and push"

say "prepush"
tools/prepush.sh >"$log/prepush.txt" 2>&1 || end SHIP-STOP "prepush: $(grep -m1 -E 'FAIL' "$log/prepush.txt" | cut -c1-200) ($log/prepush.txt)"
note=
if [ -n "$vec" ]; then
  say "vectors"
  st=$(tools/vector-check.sh "$log/vectors" 2>"$log/vector-check.txt") ||
    end SHIP-STOP "--vector: $(head -n 1 "$log/vector-check.txt" | sed 's/^vector-check: //')"
  bl=$(dirname "$st")/baseline.json && [ -f "$bl" ] || bl=
  "$pt" fnlocal --status "$st" ${bl:+--baseline "$bl"} >"$log/fnlocal.txt" 2>&1 ||
    end SHIP-STOP "--vector: $(stop1) ($log/fnlocal.txt)"
  note="; vectors pass: $(grep -v '^fnlocal:' "$log/fnlocal.txt" | paste -sd, -)"
fi

git fetch -q origin
git merge-tree --write-tree origin/master HEAD >/dev/null 2>&1 || end SHIP-STOP "conflicts with the new origin/master: ship again"
git push -q origin "$br" 2>"$log/push.txt" || end SHIP-STOP "push failed ($log/push.txt)"
if [ -s out/fastgate/enabled ]; then
  if tools/fastgate-queue.sh add "$br" >"$log/fastgate.txt" 2>&1; then note+="; fast gate queued"; else note+="; fast gate add failed ($log/fastgate.txt)"; fi
fi
end SHIP "pushed$note"
