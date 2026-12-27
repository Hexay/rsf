#!/usr/bin/env bash
# Judges a full proof again that only missed Regress-Accept trailers (prove.sh's <res>/wire-only), once they are committed:
# the same tree, replays, prepush and verdicts, so nothing runs twice. Ready writes the manifest the fast gate accepts.
# usage: tools/prove-rejudge.sh   in the branch's worktree; appends to the proof's result.txt and out/prove.log
#   exit 0 ready; 1 not ready (a trailer still missing or bad); 2 no such proof, or it no longer stands: run prove.sh
set -uo pipefail
root=$(git rev-parse --show-toplevel) && cd "$root" || exit 2
no() { echo "rejudge: $*" >&2; exit 2; }
br=$(git symbolic-ref --short -q HEAD) || no "detached HEAD"
[ -z "$(git status --porcelain --untracked-files=no)" ] || no "uncommitted changes"
res=$(ls -d "out/prove/${br//\//_}"/[0-9]*/ 2>/dev/null | sort | tail -n 1)
res=${res%/}
[ -n "$res" ] && [ -f "$res/wire-only" ] || no "the newest proof of $br doesn't lack trailers only"
v() { sed -n "s/^$1 //p" "$res/wire-only"; }
head=$(v head) base=$(v base)
[ "$(git rev-parse 'HEAD^{tree}')" = "$(v tree)" ] && git merge-base --is-ancestor "$head" HEAD || no "HEAD's tree is not the proven ${head:0:9}'s"
git fetch -q origin || no "fetch failed"
[ "$(git merge-base HEAD origin/master)" = "$base" ] || no "the merge base moved since the proof"
grep -qF " $root/$res/wire-only" "$res/wire-only.sha256" && bad=$(sha256sum --quiet -c "$res/wire-only.sha256" 2>&1 | head -n 1) && [ -z "$bad" ] ||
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
w=$(tools/proof-accept.sh write "$res" "$head" "$base" "$(v compared)" "$(v entries)" "$(v ab)" "$root/$res/bin/replay" - 2>&1) ||
  no "manifest failed: $(tail -n 1 <<<"$w")"
say "ready to ship: yes (rejudged with $(v wire | wc -l) accepted)"
end ready
