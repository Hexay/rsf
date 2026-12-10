#!/usr/bin/env bash
# One background chain from a finished fix to a pushed branch: merge origin/master, the targeted A/B set
# (tools/ab-needed.sh), build B (the compile check), tools/ab-bytes.sh --base, the trailer commit, tools/prepush.sh,
# merge-tree, push. One wake: its last line, also appended to out/ship.log, is the one message for main.
# usage: [SHIP_CHANGED_OK=1] tools/ship.sh [--dry]   (in the branch's worktree, backgrounded; --dry stops before the commit)
# A select ALL over every entry A/Bs every det entry + a 10-entry tripwire instead (the line says so).
# SHIP-STOP where judgement is needed: a merge conflict, an A/B that errored or moved entries (moved and intended:
# SHIP_CHANGED_OK=1 commits them in the trailer), a refused --base, a failed build or prepush.
set -uo pipefail
dry=
case $# in 0) ;; 1) [ "$1" = --dry ] && dry=1 || { sed -n '5p' "$0" >&2; exit 2; } ;; *) sed -n '5p' "$0" >&2; exit 2 ;; esac
root=$(git rev-parse --show-toplevel) || exit 2
cd "$root" || exit 2
br=$(git symbolic-ref --short -q HEAD) || { echo "ship: detached HEAD" >&2; exit 2; }
[ "$br" != master ] || { echo "ship: on master" >&2; exit 2; }
log=out/ship/${br//\//_}
mkdir -p "$log" || exit 2
t0=$(date +%s)
say() { echo "[$(($(date +%s) - t0))s] $*"; }
# end <SHIP|SHIP-STOP|SHIP-DRY> <text>: the line for main, printed last and kept in out/ship.log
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
if ! git merge -q --no-edit origin/master >"$log/merge.txt" 2>&1; then
  git merge --abort 2>/dev/null
  end SHIP-STOP "merging origin/master conflicts ($log/merge.txt)"
fi
say "merged origin/master"

mb=$(git merge-base origin/master HEAD)
sel=$(tools/ab-needed.sh --tripwire 10 "$mb" HEAD 2>"$log/needed.txt")
rc=$?
entries= trailer=
case $rc in
  3) trailer="AB-Skip: ${sel#skip: }" ;;
  0) entries=$(echo $sel) ;;
  *) end SHIP-STOP "ab-needed failed ($log/needed.txt)" ;;
esac
# select ALL whose picks are every entry: ab-bytes refuses that full A/B, so every det entry + ab-needed's 10-entry
# draw over the others; the wave measures the rest (FIX-AGENT-BRIEF.md § Before pushing)
fallback=
names() { sed 's#.*/##; s#\.toml$##'; }
if [ -n "$entries" ] && [ "$(wc -w <<<"$entries")" -ge "$(ls data/regress/*.toml | wc -l)" ]; then
  det=$(grep -l '^\[replay\.det\]' data/regress/*.toml | names)
  trip=$(ls data/regress/*.toml | names | grep -vxF -f <(echo "$det") | tools/ab-needed.sh --draw 10 HEAD)
  entries=$(echo $det $trip)
  fallback=" (ALL fallback: $(wc -w <<<"$det") det + $(wc -w <<<"$trip") tripwire; the wave measures the rest)"
fi

# B only for an A/B: on a skip, prepush's cargo stage is the one build (and its PASS is cached per tree)
if [ -n "$entries" ]; then
  say "build B"
  tools/locked.sh build nice -n 10 cargo build -q -j 4 --profile sim -p replay >"$log/build.txt" 2>&1 ||
    end SHIP-STOP "build failed ($log/build.txt)"
  if grep -qsl '^\[replay\.det\]' $(printf 'data/regress/%s.toml ' $entries); then
    tools/det-build.sh "$root" target/sim/replay >>"$log/build.txt" 2>&1 || end SHIP-STOP "det child build failed ($log/build.txt)"
  fi
  say "A/B: $entries"
  tools/ab-bytes.sh --base target/sim/replay $entries >"$log/ab.txt" 2>&1
  trailer=$(grep -o 'AB-Entries: .*' "$log/ab.txt" | tail -n 1 | sed 's/ *$//')
  sum=$(grep -E '^ab-bytes: [0-9]+ DIFF, [0-9]+ ERROR' "$log/ab.txt" | tail -n 1)
  [ -n "$trailer" ] && [ -n "$sum" ] || end SHIP-STOP "A/B gave no result: $(tail -n 1 "$log/ab.txt" | cut -c1-400) ($log/ab.txt)"
  fallback+=$(sed -n 's/^ab-bytes --base: A = [^,]*, \(replayed for .*\)/ (A \1)/p' "$log/ab.txt")
  [[ $sum =~ ,\ 0\ ERROR ]] || end SHIP-STOP "A/B: ${sum#ab-bytes: } ($log/ab.txt)"
  if ! [[ $trailer =~ ,\ 0\ changed ]] && [ "${SHIP_CHANGED_OK:-}" != 1 ]; then
    end SHIP-STOP "A/B moved entries: ${trailer#AB-Entries: }; intended? SHIP_CHANGED_OK=1 ($log/ab.txt)"
  fi
fi

[ -z "$dry" ] || end SHIP-DRY "would commit '$trailer'$fallback, then prepush and push"
git commit -q --allow-empty -m "${trailer%%:*} for $br" -m "$trailer" || end SHIP-STOP "trailer commit failed"

say "prepush"
tools/prepush.sh >"$log/prepush.txt" 2>&1 || end SHIP-STOP "prepush: $(grep -m1 -E 'FAIL' "$log/prepush.txt" | cut -c1-200) ($log/prepush.txt)"
git fetch -q origin
git merge-tree --write-tree origin/master HEAD >/dev/null 2>&1 || end SHIP-STOP "conflicts with the new origin/master: ship again"
git push -q origin "$br" 2>"$log/push.txt" || end SHIP-STOP "push failed ($log/push.txt)"
end SHIP "pushed; $trailer$fallback"
