#!/usr/bin/env bash
# One background chain from a finished fix to a pushed branch: merge origin/master, quickcheck, prepush, merge-tree, push.
# No agent A/B: the wave judges bytes and reports movers to their branch (MERGING.md § Declared entries).
# One wake: its last line, also appended to out/ship.log, is the one message for main.
# usage: tools/ship.sh [--det|--vector] [--dry]   (in the branch's worktree, backgrounded; --dry stops before any commit or prepush)
# Order: every check that takes minutes (quickcheck's seconds-long checks without its clippy, then prepush's clippy,
# build and unit/vector tests in one hold; 2026-12-12: the unheld clippy averaged 516 s of slot waits) runs before
# the A/B or vector run, so a test failure stops the ship before anything long (11 stops burnt 521 min, 2026-12-10..12).
# --det: for a branch whose proof is det progress, `ab-bytes --base` over the det entries `tools/det-boot.sh select`
# picks first, with the live entries `tools/ab-needed.sh` picks for the diff (all live ones when it says ALL) in the
# same run; a live entry B fails stops it (live WORSE); its AB-Entries trailer committed, so the wave counts those
# moves as declared.
# --vector: a fn-local change proven by vectors, no A/B (docs/net/VECTOR-LINE.md): `porttags fnlocal` must accept the
# diff, then tools/vector-check.sh runs every vector test and each changed port fn must pass its vectors.
# A branch queued at an older sha may be re-shipped under its name; only a branch inside the running wave waits.
# While out/fastgate/enabled exists, the push queues itself for the fast gate (docs/net/replay/FASTGATE.md).
# SHIP-STOP where judgement is needed: a merge conflict, a --det A/B with no result or an ERROR, a failed build or prepush.
set -uo pipefail
dry= det= vec=
for a in "$@"; do
  case $a in --dry) dry=1 ;; --det) det=1 ;; --vector) vec=1 ;; *) sed -n '5p' "$0" >&2; exit 2 ;; esac
done
[ -z "$det" ] || [ -z "$vec" ] || { echo "ship: --det or --vector, not both" >&2; exit 2; }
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
# a push mid-wave would race the wave's own fetch of origin/<br> (merge-batch's sha vs merge-wave's): wait for it to end
w=$(ls -d out/merge-wave/2*/ 2>/dev/null | sort | tail -n 1)
for f in out/regress/.merge-pending.* out/regress/.merge-building.*; do
  [ -e "$f" ] && kill -0 "${f##*.}" 2>/dev/null && [ -n "$w" ] && [ -e "$w/merge-$br.txt" ] &&
    end SHIP-STOP "in the running wave ${w%/}; ship again (same name) after it ends"
done
# queued at an older sha: the re-push goes ahead; the old queue entry goes STALE until it is re-added
qs=$(awk -v b="$br" '$1 == b { s = $2 } END { print substr(s, 1, 9) }' out/wave-daemon/queue.txt 2>/dev/null)
requeue=${qs:+; was queued at $qs: re-queue (tools/wave-daemon.sh add $br)}
git fetch -q origin || end SHIP-STOP "fetch failed"
self=$(git hash-object tools/ship.sh)
if ! git merge -q --no-edit origin/master >"$log/merge.txt" 2>&1; then
  git merge --abort 2>/dev/null
  end SHIP-STOP "merging origin/master conflicts ($log/merge.txt)"
fi
say "merged origin/master"
# gotcha: bash keeps running the pre-merge script, so master's new steps would skip this ship (fix-invorder4: no quickcheck)
if [ "$(git hash-object tools/ship.sh)" != "$self" ] && [ -z "${SHIP_REEXEC:-}" ]; then
  say "the merge changed tools/ship.sh: running the merged one"
  SHIP_REEXEC=1 exec tools/ship.sh "$@"
fi
say "quickcheck"
QUICKCHECK_CLIPPY=0 tools/quickcheck.sh >"$log/quickcheck.txt" 2>&1 ||
  end SHIP-STOP "quickcheck: $(grep -m1 -E 'FAIL' "$log/quickcheck.txt" | cut -c1-200) ($log/quickcheck.txt)"

if [ -n "$vec" ]; then
  stop1() { grep -m1 '^fnlocal: STOP ' "$log/fnlocal.txt" | sed 's/^fnlocal: STOP //' | cut -c1-240; }
  pt=$(tools/porttags-build.sh 2>"$log/porttags-build.txt") || end SHIP-STOP "--vector: porttags didn't build ($log/porttags-build.txt)"
  "$pt" fnlocal >"$log/fnlocal.txt" 2>&1; rc=$?
  [ $rc = 3 ] && end SHIP-STOP "--vector: no port fn changed: nothing for vectors to prove; ship without --vector"
  [ $rc = 0 ] || end SHIP-STOP "--vector: not fn-local: $(stop1) ($log/fnlocal.txt)"
fi

prepush() {
  say "prepush${1:+ ($1)}"
  tools/prepush.sh >"$log/prepush.txt" 2>&1 || end SHIP-STOP "prepush: $(grep -m1 -E 'FAIL' "$log/prepush.txt" | cut -c1-200) ($log/prepush.txt)"
}
[ -n "$dry" ] || prepush

# The live (non-det) entries ab-needed picks for the diff, as the wave's select does; every live one when it says ALL
live_entries() {
  local picks rc e
  picks=$(tools/ab-needed.sh --tripwire 10 "$(git merge-base origin/master HEAD)" HEAD 2>"$log/ab-needed.txt"); rc=$?
  [ $rc = 3 ] && return 0
  [ $rc = 0 ] || return 1
  grep -q '^ab-needed: ALL:' "$log/ab-needed.txt" && picks=$(ls data/regress/*.toml | sed 's#.*/##; s#\.toml$##') && echo ALL
  for e in $picks; do grep -q '^\[replay\.det\]' "data/regress/$e.toml" || echo "$e"; done
}

trailer= note=
if [ -n "$det" ]; then
  entries=$(tools/det-boot.sh select 2>>"$log/build.txt")
  [ -n "$entries" ] || end SHIP-STOP "--det: no det entries in data/regress"
  live=$(live_entries) || end SHIP-STOP "live selection failed ($log/ab-needed.txt)"
  # shared code: every live entry (the coordinator's call, 2026-12-11), past ab-bytes' agent full-A/B refusal
  full=; [ "${live%%$'\n'*}" = ALL ] && full=1 && live=${live#ALL} && live=${live#$'\n'}
  say "build B"
  tools/locked.sh build nice -n 10 cargo build -q -j 4 --profile sim -p replay >"$log/build.txt" 2>&1 ||
    end SHIP-STOP "build failed ($log/build.txt)"
  tools/det-build.sh "$root" target/sim/replay >>"$log/build.txt" 2>&1 || end SHIP-STOP "det child build failed ($log/build.txt)"
  say "A/B: $(wc -w <<<"$entries") det entries, $(wc -w <<<"$live") live"
  # shellcheck disable=SC2086
  AB_FULL_OK=$full tools/ab-bytes.sh --base target/sim/replay $entries $live >"$log/ab.txt" 2>&1
  trailer=$(grep -o 'AB-Entries: .*' "$log/ab.txt" | tail -n 1 | sed 's/ *$//')
  sum=$(grep -E '^ab-bytes: [0-9]+ DIFF, [0-9]+ ERROR' "$log/ab.txt" | tail -n 1)
  [ -n "$trailer" ] && [ -n "$sum" ] || end SHIP-STOP "A/B gave no result: $(tail -n 1 "$log/ab.txt" | cut -c1-400) ($log/ab.txt)"
  [[ $sum =~ ,\ 0\ ERROR ]] || end SHIP-STOP "A/B: ${sum#ab-bytes: } ($log/ab.txt)"
  # A is a seeded wave tip, where every entry passes: a live entry B fails is one this branch made worse
  worse=$(awk '$1 ~ /^(FAIL|MISSING|ERROR)$/ { print $2 }' "${sum##*kept in }/b.regress.txt" 2>/dev/null | grep -xF -f <(printf '%s\n' $live) | paste -sd, -)
  [ -z "$worse" ] || end SHIP-STOP "A/B: live WORSE: $worse (${sum##*kept in }/b.regress.txt)"
  # a det-boot entry's DIFF stands for its world's skipped entries
  changed=$(tools/det-boot.sh expand "$(sed 's/.*changed: *//' <<<"$trailer")")
  trailer=$(printf '%s, %s changed: %s' "${trailer%%,*}" "$(tr ',' '\n' <<<"$changed" | grep -c .)" "$changed" | sed 's/ *$//')
  note=$(sed -n 's/^ab-bytes --base: A = [^,]*, \(replayed for .*\)/ (A \1)/p' "$log/ab.txt")
fi

if [ -n "$vec" ]; then
  say "vectors"
  st=$(tools/vector-check.sh "$log/vectors" 2>"$log/vector-check.txt") ||
    end SHIP-STOP "--vector: $(head -n 1 "$log/vector-check.txt" | sed 's/^vector-check: //')"
  bl=$(dirname "$st")/baseline.json && [ -f "$bl" ] || bl=
  "$pt" fnlocal --status "$st" ${bl:+--baseline "$bl"} >"$log/fnlocal.txt" 2>&1 ||
    end SHIP-STOP "--vector: $(stop1) ($log/fnlocal.txt)"
  note="; vectors pass: $(grep -v '^fnlocal:' "$log/fnlocal.txt" | paste -sd, -)"
fi

[ -z "$dry" ] || end SHIP-DRY "would prepush, ${trailer:+commit '$trailer'$note, }and push${vec:+$note}"
if [ -n "$trailer" ]; then
  git commit -q --allow-empty -m "${trailer%%:*} for $br" -m "$trailer" || end SHIP-STOP "trailer commit failed"
  # the cargo stage is keyed on the tree, so this re-run is the trailer check and seconds of lint
  prepush "trailer commit"
fi
git fetch -q origin
git merge-tree --write-tree origin/master HEAD >/dev/null 2>&1 || end SHIP-STOP "conflicts with the new origin/master: ship again"
git push -q origin "$br" 2>"$log/push.txt" || end SHIP-STOP "push failed ($log/push.txt)"
# v2: while main has the fast gate enabled, every push queues itself (docs/net/replay/FASTGATE.md)
if [ -s out/fastgate/enabled ]; then
  if tools/fastgate-queue.sh add "$br" >"$log/fastgate.txt" 2>&1; then requeue="; fast gate queued"; else requeue="; fast gate add failed ($log/fastgate.txt)"; fi
fi
end SHIP "pushed${trailer:+; $trailer$note}${vec:+$note}$requeue"
