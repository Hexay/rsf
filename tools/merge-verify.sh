#!/usr/bin/env bash
# Merge one fix branch into this checkout, gate it with tools/fixgate.sh, push if green.
# usage: tools/merge-verify.sh <branch> [ref…]   (pushes HEAD to each ref, default master ballista)
# One build-lock hold (fixgate), the gate stamp (a fast-forward of a gated branch is instant) and
# the regress outcome cache (re-applied accepts don't replay). Several branches at once:
# tools/merge-wave.sh (one verify per wave). Failing entries the branch accepted (its
# Regress-Accept trailers) are re-accepted and committed; anything else stops before the push.
set -u
b=$1; shift
refs=("$@"); [ ${#refs[@]} -gt 0 ] || refs=(master ballista)
top=$(git rev-parse --show-toplevel) || exit 2
cd "$top" || exit 2
# merges jump the build/gate queues and stay local: the warm local target beats a remote slot (tools/locked.sh)
export LOCK_PRIO=1 REMOTE_SLOTS=0 RSF_LTO=thin
# fixgate builds and regresses in one call, so builds yield for the whole merge
mkdir -p out/regress && : >"out/regress/.merge-pending.$$" && : >"out/regress/.merge-building.$$" &&
  trap 'rm -f "out/regress/.merge-pending.$$" "out/regress/.merge-building.$$"' EXIT
t0=$(date +%s)
stamp() { echo "[$(($(date +%s) - t0))s] $*"; }
git fetch -q origin
base=$(git rev-parse HEAD)
m=$(git merge --no-edit "origin/$b" 2>&1); rc=$?
u=$(git diff --name-only --diff-filter=U); [ -n "$u" ] && { echo "CONFLICT $u"; exit 1; }
[ $rc = 0 ] || { echo "MERGE-FAILED"; echo "$m" | head -8; exit 1; }
stamp "merged: $(git log --oneline -1)"
out=$(FULL=1 tools/fixgate.sh 2>&1); rc=$?
echo "$out" | grep -vE '^(PASS)' | tail -n 15
if [ $rc != 0 ]; then
  log=$(echo "$out" | sed -n 's/^gate .* → //p' | head -1)
  fails=$(awk '$1 == "FAIL" { print $2 }' "$log/regress.txt" 2>/dev/null)
  other=$(grep -cE '^(ERROR|MISSING)' "$log/regress.txt" 2>/dev/null)
  # the merge driver keeps the lower ceiling, so master's own accepts since the fork are lost too
  acc=$(git log --format='%(trailers:key=Regress-Accept,valueonly)' "$base..origin/$b"
    git log --format='%(trailers:key=Regress-Accept,valueonly)' "$(git merge-base "$base" "origin/$b")..$base")
  [ -n "$fails" ] && [ "${other:-1}" = 0 ] || { stamp "NOT-PUSHED"; exit 1; }
  for e in $fails; do
    r=$(echo "$acc" | grep -m1 "^$e: " | cut -d' ' -f2-)
    [ -n "$r" ] || { stamp "NOT-PUSHED: $e failed and neither $b nor master since the fork has a Regress-Accept for it"; exit 1; }
    tools/locked.sh gate target/sim/replay regress run --accept "$r [$b]" "$e" | tail -n 1
  done
  git commit -q -m "regress: re-apply $b accepts after earlier merges shifted their causes" data/regress
  FULL=1 tools/fixgate.sh | tail -n 3 || { stamp "NOT-PUSHED"; exit 1; }
fi
# the only ratchet: fix branches don't --update, so ceilings never conflict between branches.
# Gotcha: a stamped gate skips the build, so target/sim/replay can be an older merge's (11-11: 10 ceilings
# ratcheted below master's real numbers): build HEAD first, a no-op when already current.
tools/locked.sh build cargo build -q -j 4 --profile sim -p replay -p botfarm || { stamp "NOT-PUSHED: build"; exit 1; }
tools/locked.sh gate target/sim/replay regress run --update -j "${REGRESS_J:-7}" | tail -n 1
[ -n "$(git status --porcelain data/regress)" ] && git commit -q -m "regress: ratchet after $b" data/regress && stamp "ratcheted"
# regress bisect's binaries (out/bin/<commit>/; tools/bin-prune.sh keeps them); before the push (merge-wave.sh § pass_push)
arc=0
tools/bin-archive.sh target/sim/replay || arc=1
for r in "${refs[@]}"; do
  git push -q origin "HEAD:$r" || git push -q origin "HEAD:$r" || { stamp "PUSH-FAILED $r"; exit 1; }
done
stamp "PUSHED to ${refs[*]}"
[ $arc = 0 ] || { stamp "ARCHIVE-FAILED: rerun tools/bin-archive.sh target/sim/replay"; exit 1; }
w=$(git worktree list --porcelain | awk -v b="refs/heads/$b" '/^worktree /{p=$2} $0=="branch "b{print p}')
# agents keep working in their worktree after pushing: only a clean one goes, never --force
[ -n "$w" ] && git merge-base --is-ancestor "$(git -C "$w" rev-parse HEAD)" HEAD && [ -z "$(git -C "$w" status --porcelain --untracked-files=no)" ] || exit 0
# Gotcha: CARGO_BUILD_BUILD_DIR is per workspace path, so a removed worktree's 5–28 GB build dir is orphaned (11-12: disk hit 0)
bd=$( (cd "$w" && cargo metadata -q --format-version 1 --no-deps) | python3 -I -c 'import json,sys; print(json.load(sys.stdin).get("build_directory") or "")')
[ -L "$w/out" ] && rm "$w/out"
git worktree remove "$w" && echo "removed $w" && case $bd in /srv/agents/cache/cargo/*) rm -rf "$bd" && echo "removed $bd" ;; esac
exit 0
