#!/usr/bin/env bash
# One background job from a committed fix to "ready to ship" that replays only the branch: merge origin/master (as ship.sh),
# build replay once (the gate's profile), replay the entries and captures fresh, compare them with master's baseline of the
# merge base (tools/baseline.sh: verdict, differ, payload≠, state≠, output bytes through ab-bytes.sh --baseline), with
# ship.sh's checks (trailers, quickcheck first; prepush beside the replays) and name the trailer each finding needs. With no baseline of the merge
# base yet, the newest master ancestor's that has one, naming the master commits it doesn't cover.
# usage: tools/prove.sh [--entries a,b,… | --reach | --full] [--capture <dir>]… [--base <sha>] [--exact-base] [--same-bytes] [--remote <host>] [--ship]
#   entries: by default the fast gate's sample for the diff; every entry with --full or when the diff touches FULL_SET
#   (wire-judge.py full); --reach: every entry that ran a fn the diff changes, all when that can't be told
#   (FASTGATE.md § Reach).
#   --capture <dir>: <dir>/tap.jsonl replayed `--fast --session all` plus <dir>/replay.args (one arg per line); master's side is run
#   once per (base, capture) and kept in out/baseline/captures/<base>/; master crashing on it doesn't block.
#   --base <sha>: compare with that master ancestor of HEAD instead of merging origin/master (re-proving a landed change);
#   exact, as --exact-base: wait for (or build) that commit's own baseline.
#   --same-bytes: a byte DIFF blocks (a change that must move no byte). --ship: tools/ship.sh when ready.
#   --remote buildbox: build and replay the branch side there (tools/remote-regress.sh); no --capture.
# In the branch's worktree, committed, backgrounded. Result: out/prove/<branch>/<stamp>/result.txt; the summary (≤15 lines)
# ends `PROVE ready|not-ready <branch> <sha> [<s>s] …`, also appended to out/prove.log. A ready full proof also writes
# <stamp>/manifest (tools/proof-accept.sh), which lets the fast gate land it without its full re-run.
set -uo pipefail
usage() { sed -n '7p' "$0" >&2; exit 2; }
ents= reach= full= base= ship= same= remote= exact= caps=()
while [ $# -gt 0 ]; do
  case $1 in
    --entries) ents=${2:?}; shift ;;
    --reach) reach=1 ;;
    --full) full=1 ;;
    --capture) caps+=("$(realpath -e "${2:?}")") || exit 2; shift ;;
    --base) base=${2:?} exact=1; shift ;;
    --exact-base) exact=1 ;;
    --same-bytes) same=1 ;;
    --ship) ship=1 ;;
    --remote) remote=${2:?}; shift ;;
    *) usage ;;
  esac
  shift
done
root=$(git rev-parse --show-toplevel) || exit 2
cd "$root" || exit 2
. tools/rundir-lib.sh
br=$(git symbolic-ref --short -q HEAD) || { echo "prove: detached HEAD" >&2; exit 2; }
res=out/prove/${br//\//_}/$(date +%Y%m%d-%H%M%S)
mkdir -p "$res" || exit 2
t0=$(date +%s)
say() { echo "[$(($(date +%s) - t0))s] $*" >>"$res/progress.txt"; }
sum=() block=() pp_pid=
end() {
  local l
  [ -z "$pp_pid" ] || wait "$pp_pid"
  [ -f "$res/manifest" ] || [ -f "$res/wire-only" ] || [ ! -d "$res/bin" ] || tools/rm-out.sh "$res/bin" >/dev/null
  l="$(date -Is) PROVE $1 $br $(git rev-parse --short=9 HEAD) [$(($(date +%s) - t0))s] ${*:2}"
  printf '%s\n' "${sum[@]}" "$l" | tee "$res/result.txt"
  echo "$l" >>out/prove.log
  [ "$1" = ready ] && exit 0
  exit 1
}
[ -z "$(git status --porcelain --untracked-files=no)" ] || end not-ready "uncommitted changes"
if [ -z "$base" ]; then
  git fetch -q origin || end not-ready "fetch failed"
  git -c merge.emitgen.driver=true merge -q --no-edit origin/master >"$res/merge.txt" 2>&1 || { git merge --abort 2>/dev/null; end not-ready "merging origin/master conflicts ($res/merge.txt)"; }
  base=$(git merge-base HEAD origin/master)
  # the gate regenerates emit/generated/ after its merge: without the same commit here it lands another tree than the proven one
  tools/emit-merge-regen.sh "$base" >"$res/emit-regen.txt" 2>&1 || end not-ready "emit regen: $(tail -n 1 "$res/emit-regen.txt") ($res/emit-regen.txt)"
else
  base=$(git rev-parse -q --verify "$base^{commit}") && git merge-base --is-ancestor "$base" HEAD || end not-ready "--base: not an ancestor of HEAD"
fi
head=$(git rev-parse HEAD)
say "base ${base:0:9}, head ${head:0:9}"

lint_head() {
  grep -h -E 'UNJUSTIFIED|add a commit trailer|Vector-Skip|trailers FAIL' "$res/quickcheck.txt" "$res/trailers.txt" "$res/prepush.txt" 2>/dev/null |
    sort -u | head -n 3 | sed 's/^ */  /' >"$res/lint-head.txt"
  mapfile -t -O "${#sum[@]}" sum <"$res/lint-head.txt"
  [ "$qc" = ok ] || [ -s "$res/lint-head.txt" ] || sum+=("  quickcheck: $(grep -m1 FAIL "$res/quickcheck.txt" | cut -c1-160)")
}
# seconds-long checks first: a failure ends the run before the build (a proof that can't ship costs an hour)
QUICKCHECK_CLIPPY=0 tools/quickcheck.sh >"$res/quickcheck.txt" 2>&1 && qc=ok || qc=FAIL
tools/prepush.sh --trailers "$base" HEAD >"$res/trailers.txt" 2>&1 && tl=ok || tl=FAIL
say "quickcheck $qc, trailers $tl"
if [ "$qc $tl" != "ok ok" ]; then
  sum+=("checks: quickcheck $qc, trailers $tl; not built")
  lint_head
  end not-ready "quickcheck $qc, trailers $tl ($res/quickcheck.txt, $res/trailers.txt)"
fi

all() { ls data/regress/*.toml | sed 's#.*/##; s#\.toml$##'; }
if fw=$(git diff --name-only "$base" HEAD | python3 -I tools/wire-judge.py full); then
  full=1 why="full set: $fw"
fi
if [ -n "$full" ]; then
  mapfile -t entries < <(all); why=${why:-full}
elif [ -n "$ents" ]; then
  mapfile -t entries < <(tr , '\n' <<<"$ents"); why=entries
  for e in "${entries[@]}"; do [ -f "data/regress/$e.toml" ] || end not-ready "--entries: no data/regress/$e.toml"; done
elif [ -n "$reach" ]; then
  tools/ab-needed.sh "$base" HEAD >"$res/reach.txt" 2>"$res/select.txt"
  case $? in
    0) if grep -q '^ab-needed: ALL: ' "$res/select.txt"; then
         mapfile -t entries < <(all); why="reach: all, $(sed -n 's/^ab-needed: ALL: //p' "$res/select.txt" | head -n 1 | cut -c1-140)"
       else
         mapfile -t entries <"$res/reach.txt"; why="reach"
       fi ;;
    3) mapfile -t entries < <(all | tools/ab-needed.sh --draw 5 HEAD); why="reach: none ($(cut -c7-120 "$res/reach.txt")), 5 drawn" ;;
    *) end not-ready "ab-needed failed ($res/select.txt)" ;;
  esac
else
  # the fast gate's selection (FASTGATE.md step 6)
  times=$(ls -t out/nightly/2*/regress.txt 2>/dev/null | while read -r f; do [ "$(grep -cE '^(PASS|FAIL)' "$f")" -ge 250 ] && { echo "$f"; break; }; done)
  mapfile -t entries < <(tools/ab-needed.sh --tripwire 10 --cap "${FG_SAMPLE_S:-600}" "${times:-/dev/null}" "$base" HEAD 2>"$res/select.txt")
  [ ${#entries[@]} = 1 ] && [[ ${entries[0]} == skip:* ]] && mapfile -t entries < <(all | tools/ab-needed.sh --draw 5 HEAD)
  why="the gate's sample"
fi
[ ${#entries[@]} -gt 0 ] || [ ${#caps[@]} -gt 0 ] || end not-ready "no entries selected ($why)"

if [ -n "$remote" ]; then
  [ ${#caps[@]} = 0 ] || end not-ready "--remote: captures replay locally, prove them without --remote"
  bin=$head
else
  say "build"
  tb=$(date +%s)
  RSF_LTO=thin tools/locked.sh build nice -n 10 cargo build -q -j 4 --profile sim -p replay >"$res/build.txt" 2>&1 ||
    end not-ready "build failed ($res/build.txt)"
  bin=$root/target/sim/replay
  tools/det-build.sh "$PWD" "$bin" >>"$res/build.txt" 2>&1 || say "det child build failed: det entries will error"
  [ "$("$bin" --build-info 2>/dev/null | jq -r '"\(.commit) \(.dirty)"')" = "$head false" ] || end not-ready "the built replay isn't HEAD's clean build"
  # the gate doesn't build when it accepts this proof, so its check of the input list runs here (FASTGATE.md step 5)
  bdir=$(cargo metadata -q --format-version 1 --no-deps | jq -r '.build_directory // .target_directory')
  python3 -I tools/replay_inputs.py outside "$bdir/sim" >"$res/replay-inputs.txt" 2>&1 ||
    end not-ready "replay inputs: $(tail -n 1 "$res/replay-inputs.txt" | cut -c1-300)"
  # Gotcha: prepush's cargo builds into the same target/ while the replays run: they run a copy (det child: <exe>-physx)
  mkdir -p "$res/bin" && cp --reflink=auto "$bin" "$res/bin/replay" || end not-ready "copying the replay to $res/bin failed"
  for x in -physx -physx.failed; do [ ! -f "$bin$x" ] || cp --reflink=auto "$bin$x" "$res/bin/replay$x" || end not-ready "copying replay$x failed"; done
  bin=$root/$res/bin/replay
  say "built in $(($(date +%s) - tb))s"
fi
# prepush (build lock, heavy rustcs) beside the replays (gate lock); mem-admit arbitrates both.
# PROVE_PREPUSH_PREFER=remote-only: on buildbox, so its rustcs take none of the replays' cores or memory
tp=$(date +%s)
env ${PROVE_PREPUSH_PREFER:+RBUILD_PREFER="$PROVE_PREPUSH_PREFER" RBUILD_REMOTE_AHEAD=0} tools/prepush.sh >"$res/prepush.txt" 2>&1 </dev/null &
pp_pid=$!
say "prepush started"

# cmp: the master commit compared against; the merge base's own baseline, else (not --exact-base) the newest ancestor's
cmp=$base vs="vs master ${base:0:9}"
if [ -z "$exact" ] && ! tools/baseline.sh status "$base" >/dev/null 2>&1 && bl=$(tools/baseline.sh newest "$base" 2>/dev/null); then
  cmp=$(cat "$bl/commit")
  echo "baseline: ${base:0:9} has none ready ($(tools/baseline.sh status "$base" 2>&1 | head -n 1)); newest ancestor's: ${cmp:0:9}" >"$res/baseline.txt"
  git log --first-parent --format='%h %s' "$cmp..$base" >"$res/uncovered.txt"
  vs="vs master ${cmp:0:9}, the newest baseline: $(wc -l <"$res/uncovered.txt") master commit(s) up to the merge base ${base:0:9} not covered ($res/uncovered.txt; the gate checks against tip)"
else
  bl=$(tools/baseline.sh get "$base" 2>"$res/baseline.txt") || end not-ready "no baseline for ${base:0:9} ($res/baseline.txt)"
fi
[ "$(cat "$bl/commit")" = "$cmp" ] || end not-ready "baseline $bl is not ${cmp:0:9}'s: refused"
say "baseline $bl ($(head -n 1 "$res/baseline.txt" | grep . || echo ready))"

if [ ${#entries[@]} -gt 0 ]; then
  tr0=$(date +%s)
  [ -n "$remote" ] || export AB_J=${AB_J:-$(. tools/lock-lib.sh 2>/dev/null && replay_jobs "$root" || echo 7)}
  say "replays -j ${AB_J:-7}"
  tools/ab-bytes.sh --baseline "$bl" ${remote:+--remote "$remote"} "$bin" "${entries[@]}" >"$res/ab.txt" 2>&1
  ab=$(tail -n 1 "$res/ab.txt" | grep -o '(out/ab-runs/[^)]*)' | tr -d '()')
  [ -n "$ab" ] && [ -f "$ab/b.regress.txt" ] || end not-ready "ab-bytes ran nothing ($res/ab.txt)"
  if [ -n "$remote" ]; then
    cp "$ab/remote.txt" "$res/remote.txt"
    say "remote: $(paste -sd' ' "$ab/remote.txt" | cut -c1-300)"
    [ "$(jq -r '"\(.commit) \(.dirty)"' "$ab/b.build-info.json" 2>/dev/null)" = "$head false" ] || end not-ready "$remote's replay isn't HEAD's clean build ($ab/remote.txt)"
  fi
  say "branch side: ${#entries[@]} entries in $(($(date +%s) - tr0))s"
  regress_table "$ab/b.regress.txt" >"$res/branch.tsv"
  # cmp: `better|same|worse <entry>: <verdict a→b> <metric a→b>…` per entry, base table first
  awk -F'\t' 'function r(v) { return v == "PASS" ? 0 : v == "FAIL" ? 1 : 2 }
    function x(s) { sub(/\/.*/, "", s); return s == "-" ? -1 : s + 0 }
    NR == FNR { b[$1] = $0; next }
    { split(b[$1], a, "\t"); up = dn = 0; d = ""
      if (!($1 in b)) { print "worse " $1 ": not in the baseline"; next }
      if (r($2) != r(a[2])) { (r($2) > r(a[2])) ? up++ : dn++; d = d " " a[2] "→" $2 }
      split("differ payload≠ state≠", m, " ")
      for (i = 3; i <= 5; i++) if (x($i) >= 0 && x(a[i]) >= 0 && x($i) != x(a[i])) { (x($i) > x(a[i])) ? up++ : dn++; d = d " " m[i - 2] " " x(a[i]) "→" x($i) }
      print (up ? "worse" : dn ? "better" : "same") " " $1 ":" d }' "$bl/table.tsv" "$res/branch.tsv" >"$res/compare.txt"
  for k in better same worse; do eval "n_$k=$(grep -c "^$k " "$res/compare.txt")"; done
  sum+=("entries ($why): ${#entries[@]}; better $n_better, same $n_same, worse $n_worse; bytes: $(grep -c '^same ' "$res/ab.txt") same, $(grep -c '^DIFF ' "$res/ab.txt") DIFF, $(grep -c '^ERROR ' "$res/ab.txt") ERROR")
  dl=$(grep '^DIFF ' "$res/ab.txt" | cut -d: -f1 | cut -d' ' -f2)
  [ -z "$dl" ] || sum+=("DIFF: $(head -n 12 <<<"$dl" | paste -sd' ')$([ "$(wc -l <<<"$dl")" -gt 12 ] && echo " (+$(($(wc -l <<<"$dl") - 12)))")")
  [ -n "$same" ] && [ -n "$dl" ] && block+=("--same-bytes: $(wc -l <<<"$dl") entries DIFF")
  grep '^worse ' "$res/compare.txt" | head -n 3 | while read -r l; do echo "  $l"; done >"$res/worse-head.txt"
  mapfile -t -O "${#sum[@]}" sum <"$res/worse-head.txt"
  # wire FAILs the base passes: the gate fails them unless a trailer accepts them
  accepted=$(git log --format='%(trailers:key=Regress-Accept,valueonly,separator=%x0A)' "$base..HEAD" | cut -d: -f1 | sort -u)
  python3 -I tools/wire-judge.py verdicts "$ab/b.regress.txt" >"$res/verdicts.tsv"
  int=() miss=()
  while IFS=$'\t' read -r e st cls w; do
    [ "$(awk -F'\t' -v e="$e" '$1 == e { print $2 }' "$bl/table.tsv")" = PASS ] || continue
    case $cls in
      internal) int+=("$e") ;;
      wire) grep -qxF "$e" <<<"$accepted" || { block+=("wire $e"); miss+=("Regress-Accept: $e: <vanilla evidence; main agrees first>  [${w:0:80}]"); } ;;
      *) block+=("error $e") ;;
    esac
  done <"$res/verdicts.tsv"
  [ ${#int[@]} = 0 ] || sum+=("internal-only FAILs (tracked items at the gate): ${int[*]:0:8}")
  for m in "${miss[@]:0:3}"; do sum+=("missing trailer, or a fix: $m"); done
  [ ${#miss[@]} -le 3 ] || sum+=("  (+$((${#miss[@]} - 3)) more: $res/verdicts.tsv)")
fi

for c in "${caps[@]}"; do
  extra=(); [ -f "$c/replay.args" ] && mapfile -t extra <"$c/replay.args"
  key=$(printf '%s %s' "$c" "${extra[*]}" | sha256sum | cut -c1-16)
  cb=out/baseline/captures/$base/$key
  # cap_run <replay> <out dir>: one capture replay (its exit status in <out dir>.exit), then its totals and sums;
  # fails when the replay wrote no report (crashed)
  cap_run() {
    LOCK_ENTRIES=1 tools/locked.sh gate "$1" "$c/tap.jsonl" --fast --session all "${extra[@]}" --out "$2" >"$2.log" 2>&1
    echo $? >"$2.exit"
    local t
    t=$(jq -c '{differ: .totals.differ, payload: .totals.payload, state: (.state.totals.differences // "-")}' "$2/report.json" 2>/dev/null) &&
      echo "$t" >"$2/totals.json" && run_sums "$2" | sort >"$2/sums"
  }
  cn=$(basename "$c")
  if [ ! -f "$cb/totals.json" ]; then
    mkdir -p "$(dirname "$cb")"
    # a crash isn't kept: the next prove of this base runs master's side again
    (flock 9; [ -f "$cb/totals.json" ] || { mb=$(tools/replay-at.sh "$base" | tail -n 1) && cap_run "$mb" "$cb.tmp.$$" && mv -T "$cb.tmp.$$" "$cb"; }) 9>"$cb.lock"
  fi
  mkdir -p "$res/cap-$key"
  if ! cap_run "$bin" "$res/cap-$key/run"; then
    block+=("capture $cn: branch crashed")
    sum+=("capture $cn: branch: crashed (exit $(cat "$res/cap-$key/run.exit")) ($res/cap-$key/run.log)")
    continue
  fi
  if [ ! -f "$cb/totals.json" ]; then
    # master crashing on the capture is the state a crash fix starts from: the branch's counts are its proof
    if [ -f "$cb.tmp.$$.exit" ]; then
      sum+=("capture $cn: master: crashed (exit $(cat "$cb.tmp.$$.exit")) ($cb.tmp.$$.log); branch: $(jq -r \
        'to_entries | map("\(.key) \(.value)") | join(", ")' "$res/cap-$key/run/totals.json")")
    else
      block+=("capture $cn: no master side"); sum+=("capture $cn: master's replay didn't run (tools/replay-at.sh ${base:0:9})")
    fi
    continue
  fi
  bytes=$(cmp -s "$cb/sums" "$res/cap-$key/run/sums" && echo same || echo DIFF)
  sum+=("capture $cn: $(jq -nr --argjson a "$(cat "$cb/totals.json")" --argjson b "$(cat "$res/cap-$key/run/totals.json")" \
    '[$a | keys[] as $k | "\($k) \($a[$k])→\($b[$k])"] | join(", ")'), bytes $bytes")
done

tw=$(date +%s)
wait "$pp_pid" && pp=ok || pp=FAIL
pp_pid=
say "prepush $pp in $(($(stat -c %Y "$res/prepush.txt") - tp))s, waited $(($(date +%s) - tw))s for it"
sum+=("checks: quickcheck $qc, trailers $tl, prepush $pp")
[ "$pp" = ok ] || block+=(pp)
lint_head
[ "$pp" = ok ] || sum+=("  prepush: $(grep -m1 FAIL "$res/prepush.txt" | cut -c1-160)")
sum=("prove ${br} ${head:0:9} $vs" "${sum[@]}")
if [ ${#block[@]} -gt 0 ]; then
  sum+=("ready to ship: no (${block[*]})")
  # only trailers or prepush: prove-rejudge.sh can judge these replays again once they are fixed
  if [ -n "$full" ] && [ -z "$remote" ] && [ ${#entries[@]} = "$(all | wc -l)" ] && ! printf '%s\n' "${block[@]}" | grep -qvE '^(wire |pp$)'; then
    { echo "head $head"; echo "tree $(git rev-parse "$head^{tree}")"; echo "base $base"; echo "compared $cmp"
      echo "entries ${#entries[@]}"; echo "ab $(realpath "$ab")"; printf '%s\n' "${block[@]}"; } >"$res/wire-only"
    { find "$(realpath "$ab")/b" -maxdepth 1 -name '*.sums'; realpath "$ab/b.regress.txt" "$res"/{wire-only,compare.txt,verdicts.tsv}
      find "$root/$res/bin" -type f; } | sort | xargs -d '\n' sha256sum >"$res/wire-only.sha256"
    sum+=("commit the trailers or a fix outside the replay's build inputs, then tools/prove-rejudge.sh: no second replay")
  fi
  end not-ready "$res/result.txt"
fi
sum+=("ready to ship: yes")
# before ship.sh queues it: the gate looks for this manifest
if [ -n "$full" ] && [ ${#entries[@]} = "$(all | wc -l)" ]; then
  if ! w=$(tools/proof-accept.sh write "$res" "$head" "$base" "$cmp" "${#entries[@]}" "$ab" "$([ -n "$remote" ] && echo - || echo "$bin")" "${remote:--}" 2>&1); then
    say "manifest failed: $w"
    sum+=("no manifest, the gate re-runs every entry: $(tail -n 1 <<<"$w" | cut -c1-200)")
  fi
fi
if [ -n "$ship" ]; then sum+=("ship: $(tools/ship.sh 2>&1 | tail -n 1)"); fi
end ready "$res/result.txt"
