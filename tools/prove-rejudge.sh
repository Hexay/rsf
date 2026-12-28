#!/usr/bin/env bash
# Judges a full proof again that failed only on Regress-Accept trailers or on prepush (prove.sh's <res>/wire-only), once
# the trailers or the fix are committed: the same replays and verdicts, so nothing replays twice. The tree may differ from
# the proven one only outside the replay's build inputs (tests, tooling, docs), as at the gate; prepush then runs on it.
# Ready writes the manifest the fast gate accepts.
# usage: tools/prove-rejudge.sh   in the branch's worktree, backgrounded when prepush has to run (PROVE_PREPUSH_PREFER as
#   prove.sh); appends to the proof's result.txt and out/prove.log
#   exit 0 ready; 1 not ready (a trailer missing or bad, prepush fails); 2 no such proof, or it no longer stands: run prove.sh
set -uo pipefail
root=$(git rev-parse --show-toplevel) && cd "$root" || exit 2
no() { echo "rejudge: $*" >&2; exit 2; }
br=$(git symbolic-ref --short -q HEAD) || no "detached HEAD"
[ -z "$(git status --porcelain --untracked-files=no)" ] || no "uncommitted changes"
res=$(ls -d "out/prove/${br//\//_}"/[0-9]*/ 2>/dev/null | sort | tail -n 1)
res=${res%/}
[ -n "$res" ] && [ -f "$res/wire-only" ] || no "the newest proof of $br failed more than trailers and prepush"
v() { sed -n "s/^$1 //p" "$res/wire-only"; }
head=$(v head) base=$(v base) pp=
git merge-base --is-ancestor "$head" HEAD || no "HEAD doesn't contain the proven ${head:0:9}"
if [ "$(git rev-parse 'HEAD^{tree}')" != "$(v tree)" ]; then
  t=$(python3 -I tools/replay_inputs.py touched "$head" 2>&1)
  [ $? = 3 ] || no "a replay build input differs from the proven ${head:0:9}: $(tail -n 1 <<<"$t" | cut -c1-160)"
  pp=1
fi
grep -qx pp "$res/wire-only" && pp=1
git fetch -q origin || no "fetch failed"
[ "$(git merge-base HEAD origin/master)" = "$base" ] || no "the merge base moved since the proof"
grep -qF " $(realpath "$res/wire-only")" "$res/wire-only.sha256" && bad=$(sha256sum --quiet -c "$res/wire-only.sha256" 2>&1 | head -n 1) && [ -z "$bad" ] ||
  no "result files changed or missing: ${bad:-wire-only not hashed}"
say() { echo "$*" | tee -a "$res/result.txt"; }
end() {
  echo "$(date -Is) PROVE $1 $br $(git rev-parse --short=9 HEAD) [rejudged] $res/result.txt" | tee -a "$res/result.txt" out/prove.log
  [ "$1" = ready ]
  exit
}
tools/prepush.sh --trailers "$base" HEAD >"$res/trailers.txt" 2>&1 || { say "trailers FAIL ($res/trailers.txt)"; end not-ready; }
accepted=$(git log --format='%(trailers:key=Regress-Accept,valueonly,separator=%x0A)' "$base..HEAD" | cut -d: -f1 | sort -u)
miss=$(v wire | grep -vxF -f <(echo "${accepted:--}"))
[ -z "$miss" ] || { say "ready to ship: no (no trailer: $(paste -sd' ' <<<"$miss"))"; end not-ready; }
if [ -n "$pp" ]; then
  env ${PROVE_PREPUSH_PREFER:+RBUILD_PREFER="$PROVE_PREPUSH_PREFER" RBUILD_REMOTE_AHEAD=0} tools/prepush.sh >"$res/prepush.txt" 2>&1 </dev/null ||
    { say "ready to ship: no (prepush: $(grep -m1 FAIL "$res/prepush.txt" | cut -c1-160))"; end not-ready; }
fi
w=$(tools/proof-accept.sh write "$res" "$head" "$base" "$(v compared)" "$(v entries)" "$(v ab)" "$root/$res/bin/replay" - 2>&1) ||
  no "manifest failed: $(tail -n 1 <<<"$w")"
say "ready to ship: yes (rejudged with $(v wire | wc -l) accepted${pp:+, prepush ok})"
end ready
