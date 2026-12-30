#!/usr/bin/env bash
# Fast gate: one pushed branch to master, judged wire-exact (docs/net/replay/FASTGATE.md).
# usage: tools/fastgate.sh [--dry] <branch> [<sha>]   (FG_ROOT: the gate checkout, default the main checkout)
# Under out/coord/.wave.lock (never beside a merge wave or another gate), on a detached HEAD: origin/master, merge
# <sha> (default origin/<branch>), trailer check, prepush (the touched packages: seconds when the branch's own prepush
# passed this tree), replay build, the diff's wire-replay sample (every entry when `wire-judge.py full` names a risky path;
# else tools/ab-needed.sh: select's picks, capped to
# FG_SAMPLE_S=240 s of wall by directness (tools/sample-cap.py), + 10 tripwire; capped ones in out/fastgate/capped.log),
# Regress-Accept trailers, tools/wave-judge.sh; then the ratchet commit, binary archive, push to master. A ready full proof
# of this tree against this tip (tools/proof-accept.sh) stands in for the sample's replays.
# --dry: all of that but the commit, archive and push; no wave lock, priority or marks (a private FG_ROOT only).
# Last line, also in out/fastgate/log: `FASTGATE PASS|FAIL|DRY <branch> <sha> [<s>s] <detail>`; exit 0 on PASS/DRY.
set -uo pipefail
dry=
[ "${1:-}" = --dry ] && { dry=1; shift; }
[ $# = 1 ] || [ $# = 2 ] || { sed -n '3p' "$0" >&2; exit 2; }
br=$1 want=${2:-}
g=${FG_ROOT:-/srv/agents/work/rustframework}
lock=$g/out/coord/.wave.lock
if [ -z "$dry" ] && [ -z "${FG_LOCKED:-}" ]; then
  mkdir -p "$g/out/coord" || exit 2
  # -o: builds' daemons (sccache) must not inherit the lock
  FG_LOCKED=1 exec flock -o "$lock" "$0" "$@"
fi
cd "$g" || exit 2
[ -n "$dry" ] || echo "pid $$ since $(date -Is): fastgate $br" >"$lock.who"
# gate priority (docs/net/LOCKS.md § Gate priority); the replays' run dirs outlive other prunes (regress/lease.rs)
export REMOTE_SLOTS=0 RSF_LTO=thin RSF_REGRESS_LEASE=$$
# a dry run queues like an agent: no priority, no marks (a live wave keeps the box)
mark() { [ -n "$dry" ] || : >"out/regress/.merge-$1.$$"; }
[ -n "$dry" ] || export LOCK_PRIO=1
bin=target/sim/replay jobs=${FG_JOBS:-7}
t0=$(date +%s)
log=out/fastgate/runs/$(date +%Y%m%d-%H%M%S)-${br//\//_}
mkdir -p "$log" || exit 2
sha=
say() { echo "[$(($(date +%s) - t0))s] $*"; }
# new tracked items of a run that doesn't land: checkout -f keeps untracked files, and a dirty checkout stops the next gate
untrack() { git ls-files -z --others --exclude-standard -- data/tracked | xargs -0 -r rm -f --; }
done_=
cleanup() {
  rm -f "out/regress/.merge-building.$$" "out/regress/.merge-pending.$$"
  [ -n "$done_" ] || { untrack; git checkout -q -f --detach "${base:-origin/master}" 2>/dev/null; }
}
trap cleanup EXIT
end() {
  local l
  l="$(date -Is) FASTGATE $1 $br ${sha:0:9} [$(($(date +%s) - t0))s] ${*:2}"
  echo "$l" >>out/fastgate/log
  echo "$l"
  [ "$1" = FAIL ] && exit 1
  exit 0
}
git fetch -q origin || end FAIL "infra: fetch failed"
sha=$(git rev-parse -q --verify "${want:-origin/$br}^{commit}") || end FAIL "no commit ${want:-origin/$br}"
[ -z "$(git status --porcelain --untracked-files=no)" ] || end FAIL "infra: gate checkout $g is dirty"
git checkout -q --detach origin/master || end FAIL "infra: checkout origin/master failed in $g"
base=$(git rev-parse HEAD)
# emit/generated/ takes master's side, then is regenerated (tools/emit-merge-regen.sh)
if ! git -c merge.emitgen.driver=true merge --no-ff --no-edit -q -m "Merge $br (fast gate)" "$sha" >"$log/merge.txt" 2>&1; then
  git merge --abort
  end FAIL "merge: conflict with origin/master ($log/merge.txt)"
fi
tools/emit-merge-regen.sh "$base" >"$log/emit-regen.txt" 2>&1 || end FAIL "emit regen: $(tail -n 1 "$log/emit-regen.txt") ($log/emit-regen.txt)"
tools/prepush.sh --trailers "$base" "$sha" >"$log/trailers.txt" 2>&1 || end FAIL "trailers: $(grep -m1 FAIL "$log/trailers.txt" | cut -c1-200)"
# every Regress-Accept trailer, `<entry>\t<reason> [<branch>]`; accepts-used.tsv: those applied
git log --format='%(trailers:key=Regress-Accept,valueonly,separator=%x0A)' "$base..$sha" |
  awk -F': *' -v b="$br" 'NF >= 2 && $2 != "" { e = $1; sub(/^[^:]*: */, ""); print e "\t" $0 " [" b "]" }' >"$log/accepts.tsv"
: >"$log/accepts-used.tsv"

if tools/docs-only.sh "$base" >/dev/null; then
  say "docs-only: no build or replay"
  n=0
else
  mark building
  say "prepush"
  # the branch passed at this sha and only master moved since: the build below compiles the merge, the nightly tests it
  pre=()
  grep -qs "^${sha:0:9} " out/prepush-pass/* && pre=(--pre)
  QUICKCHECK_CLIPPY=0 tools/prepush.sh "${pre[@]}" >"$log/prepush.txt" 2>&1 || end FAIL "prepush: $(grep -m1 FAIL "$log/prepush.txt" | cut -c1-200) ($log/prepush.txt)"
  all() { ls data/regress/*.toml | sed 's#.*/##; s#\.toml$##'; }
  # a ready full proof of this tree against this tip stands in for the build and the replays (FASTGATE.md § Proof
  # accepted): its outcomes, cached under its kept replay's bytes, ratchet and are judged as a replay's would be
  proof=
  if pr=$(tools/proof-accept.sh check "$base" 2>"$log/proof.txt"); then
    mapfile -t sample < <(all)
    pbin=$(sed -n 's/^bin //p' "$pr/manifest")
    "$pbin" regress run --update --cached-only -j "$jobs" "${sample[@]}" >"$log/regress.txt" 2>&1
    rc=$? got=$(grep -cE '^(PASS|FAIL|ERROR|MISSING) ' "$log/regress.txt")
    if [[ $rc == [01] ]] && [ "$got" = ${#sample[@]} ]; then
      proof=${pr#out/prove/} bin=$pbin
      echo "proof-accepted: $pr" >"$log/select.txt"
      printf 'dir %s\nsums %s/b\n' "$pr" "$(sed -n 's/^ab //p' "$pr/manifest")" >"$log/proof"
    else
      echo "${pr#out/prove/}: cached run exit $rc, $got of ${#sample[@]} lines: $(grep -m1 '^regress: ' "$log/regress.txt" | cut -c1-120)" >>"$log/proof.txt"
      git checkout -q -- data/regress
    fi
  fi
  [ -z "$proof" ] && [ -s "$log/proof.txt" ] && [ -z "$dry" ] &&
    echo "$(date -Is) PROOF-FALLBACK $br ${sha:0:9}: $(tail -n 1 "$log/proof.txt" | cut -c1-240)" >>out/fastgate/events.log
  if [ -z "$proof" ]; then
    say "build"
    tools/locked.sh build nice -n 5 cargo build -q -j 4 --profile sim -p replay >"$log/build.txt" 2>&1 ||
      end FAIL "build ($log/build.txt)"
    # prepush.sh skips replay's build by this list, so it must stay complete (an accepted proof checked its own build)
    bdir=$(cargo metadata -q --format-version 1 --no-deps | jq -r '.build_directory // .target_directory')
    python3 -I tools/replay_inputs.py outside "$bdir/sim" >"$log/replay-inputs.txt" 2>&1 ||
      end FAIL "replay inputs: $(tail -n 1 "$log/replay-inputs.txt" | cut -c1-300)"
    tools/det-build.sh "$PWD" "$bin" >>"$log/build.txt" 2>&1 || say "det child build failed: det entries will error"
  fi
  mark pending; rm -f "out/regress/.merge-building.$$"
  tb=$(date +%s)
  # per-entry seconds for the cap: the newest full regress
  times=$(ls -t out/nightly/2*/regress.txt 2>/dev/null |
    while read -r f; do [ "$(grep -cE '^(PASS|FAIL)' "$f")" -ge 250 ] && { echo "$f"; break; }; done)
  if [ -n "$proof" ]; then
    :
  elif full=$(git diff --name-only "$base" HEAD | python3 -I tools/wire-judge.py full); then
    mapfile -t sample < <(all)
    echo "full set: $full" >"$log/select.txt"
    [ -n "$dry" ] || echo "$(date -Is) FULLSET $br ${sha:0:9} ${#sample[@]} entries: $full" >>out/fastgate/events.log
  else
    mapfile -t sample < <(tools/ab-needed.sh --tripwire 10 --cap "${FG_SAMPLE_S:-240}" "${times:-/dev/null}" "$base" HEAD 2>"$log/select.txt")
    # nothing covered: a tripwire alone
    [ ${#sample[@]} = 1 ] && [[ ${sample[0]} == skip:* ]] && mapfile -t sample < <(all | tools/ab-needed.sh --draw 5 HEAD)
  fi
  [ ${#sample[@]} -gt 0 ] || end FAIL "sample selection failed ($log/select.txt)"
  # an accept is applied only to an entry that ran: every entry a trailer names joins the sample, past the cap
  mapfile -t forced < <(cut -f1 "$log/accepts.tsv" | sort -u | while read -r e; do [ -f "data/regress/$e.toml" ] && echo "$e"; done |
    grep -vxF -f <(printf '%s\n' "${sample[@]}"))
  [ ${#forced[@]} -gt 0 ] && { sample+=("${forced[@]}"); echo "accept-forced: ${forced[*]}" >>"$log/select.txt"; }
  n=${#sample[@]}
  # picks past the budget: the nightly replays them, and its bisect names this merge as their suspect
  sed -n 's/^ab-needed: capped: \([^ ]*\) .*/\1/p' "$log/select.txt" | grep -vxF -f <(printf '%s\n' "${forced[@]}") >"$log/capped.txt"
  say "sample: $n entries, $(wc -l <"$log/capped.txt") capped ($(grep -m1 -oE 'sample-cap: .*|full set: .*' "$log/select.txt" || echo 'select picks + tripwire'))"
  [ -n "$proof" ] || tools/locked.sh gate "$bin" regress run --update -j "$jobs" "${sample[@]}" >"$log/regress.txt" 2>&1
  say "$(tail -n 1 "$log/regress.txt")"
  # Gotcha: timeouts come in bursts under memory thrash; one quiet rerun
  mapfile -t slow < <(awk '$1 == "ERROR" && /timed out/ { print $2 }' "$log/regress.txt")
  [ ${#slow[@]} -gt 0 ] && tools/locked.sh gate "$bin" regress run --update -j 2 "${slow[@]}" >"$log/regress-retry.txt" 2>&1
  # +1 rises the rerun cleared (WIRE-JUDGE.md § Noise)
  [ -n "$dry" ] || sed -nE 's/^PASS +([^ ]+) .* — noise: (.*)/\1 \2/p' "$log"/regress*.txt | sed -E 's/ — .*//; s/ \[[0-9.]+s.*//' |
    while read -r l; do echo "$(date -Is) NOISE $l [$br ${sha:0:9}]"; done >>out/fastgate/events.log
  # Regress-Accept trailers on failing entries, one run per reason
  mapfile -t failing < <(python3 -I tools/wire-judge.py verdicts "$log"/regress*.txt | cut -f1)
  awk -F'\t' 'NR == FNR { f[$1] = 1; next } f[$1]' <(printf '%s\n' "${failing[@]}") "$log/accepts.tsv" >"$log/accepts-used.tsv"
  while IFS= read -r reason; do
    mapfile -t names < <(awk -F'\t' -v r="$reason" '$2 == r { print $1 }' "$log/accepts-used.tsv")
    tools/locked.sh gate "$bin" regress run --accept "$reason" -j "$jobs" "${names[@]}" >>"$log/accept.txt" 2>&1
  done < <(cut -f2 "$log/accepts-used.tsv" | sort -u)
  tools/wave-judge.sh --bin "$bin" -j "$jobs" "$log" "$base" "$br=$sha" >"$log/judge.txt" 2>&1 ||
    end FAIL "wire: $(paste -sd' ' "$log/judge-fails.txt" 2>/dev/null) ($log/judge.txt)"
  say "judged in $(($(date +%s) - tb))s after the build: $(tail -n 1 "$log/judge.txt")"
fi
# an accept the gate didn't apply is named in events.log, never dropped
unused_why() {
  [ -f "data/regress/$1.toml" ] || { echo "no entry data/regress/$1.toml"; return; }
  [ "${n:-0}" != 0 ] || { echo "nothing replayed (docs-only)"; return; }
  grep -qE "^PASS +$1 " "$log"/regress*.txt 2>/dev/null && { echo "passed: nothing to accept"; return; }
  echo "no FAIL verdict ($log/regress.txt)"
}
cut -f1 "$log/accepts.tsv" | sort -u | comm -23 - <(cut -f1 "$log/accepts-used.tsv" | sort -u) |
  while read -r e; do echo "$(date -Is) ACCEPT-UNUSED $e: $(unused_why "$e") [$br ${sha:0:9}]"; done >"$log/accepts-unused.txt"
[ -n "$dry" ] || cat "$log/accepts-unused.txt" >>out/fastgate/events.log
tracked=$(grep -cE '^(INTERNAL|UNATTRIBUTED) ' "$log/judge.txt" 2>/dev/null)
[ -z "$dry" ] || end DRY "would land: sample ${n:-0}, $(wc -l <"$log/capped.txt" 2>/dev/null || echo 0) capped, ${tracked:-0} tracked item(s) ($log)"

git add data/regress
[ -d data/tracked ] && git add data/tracked
git diff --cached --quiet || git commit -q -m "regress: ratchet after fast gate ($br)"
h=$(git rev-parse HEAD)
[ "${n:-0}" = 0 ] || tools/bin-archive.sh "$bin" >"$log/archive.txt" 2>&1 || end FAIL "infra: archive of $h failed ($log/archive.txt)"
git push -q origin HEAD:master 2>"$log/push.txt" || end FAIL "push: master moved or refused ($log/push.txt); re-queue"
done_=1
echo "$h" >"$log/head"
# `<landed sha> <branch> <entry,…>`: tools/nightly.sh's suspects for a failure in an entry the gate skipped
[ -s "$log/capped.txt" ] && echo "$h $br $(paste -sd, "$log/capped.txt")" >>out/fastgate/capped.log
# ballista follows master
git push -q origin HEAD:ballista 2>>"$log/push.txt" || say "ballista push refused ($log/push.txt)"
# the branch is gone once landed, unless the agent pushed again meanwhile (its new sha queues on)
[ "$(git ls-remote origin "refs/heads/$br" | cut -f1)" = "$sha" ] && git push -q origin --delete "$br" 2>/dev/null
# vector status and baseline of the new tip, both off by default: the nightly makes them for its own tip
# Gotcha: `a && b &` backgrounds a subshell that keeps our stdout, so the daemon's `$(fastgate.sh | tail)` waits for b
if [ "${FG_VECSTATUS:-0}" = 1 ] && mkdir -p out/vectors-status; then
  setsid nohup tools/vecstatus-after.sh "$h" >>out/vectors-status/after.log 2>&1 </dev/null &
fi
if [ "${FG_BASELINE:-0}" = 1 ] && mkdir -p out/baseline; then
  setsid nohup tools/baseline.sh after "$h" >>out/baseline/after.log 2>&1 </dev/null &
fi
end PASS "landed ${h:0:9}; sample ${n:-0}, $(wc -l <"$log/capped.txt" 2>/dev/null || echo 0) capped, ${tracked:-0} tracked item(s)${proof:+; proof-accepted $proof}"
